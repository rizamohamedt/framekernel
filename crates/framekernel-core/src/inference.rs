use crate::{Error, Result, process, workspace::Workspace};
use rusqlite::{OptionalExtension, params};
use serde::{Deserialize, Serialize};
use std::{path::Path, process::Command, time::Duration};

const WORKER: &str = include_str!("../../../workers/python/infer.py");

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Detection {
    pub r#box: [f64; 4],
    pub class_id: u32,
    pub label: String,
    pub score: f64,
}

#[derive(Debug, Deserialize)]
struct WorkerResponse {
    protocol_version: u32,
    model: String,
    torch_version: String,
    detections: Vec<Detection>,
}

#[derive(Debug, Serialize)]
pub struct InferenceRun {
    pub id: i64,
    pub artifact_id: Option<i64>,
    pub dataset: String,
    pub video_hash: String,
    pub timestamp: f64,
    pub model: String,
    pub torch_version: String,
    pub detections: Vec<Detection>,
}

impl Workspace {
    pub fn infer(
        &self,
        dataset: &str,
        hash: &str,
        timestamp: f64,
        threshold: f64,
        python: &Path,
    ) -> Result<InferenceRun> {
        if !threshold.is_finite() || !(0.0..=1.0).contains(&threshold) {
            return Err(Error::Invalid("threshold must be between 0 and 1".into()));
        }
        let temp = tempfile::tempdir()?;
        let script = temp.path().join("worker.py");
        let artifact = self.extract_frame_artifact(dataset, hash, timestamp)?;
        std::fs::write(&script, WORKER)?;
        std::fs::write(
            temp.path().join("weights.py"),
            include_str!("../../../workers/python/weights.py"),
        )?;
        let result = process::run(
            Command::new(python)
                .arg(&script)
                .arg(&artifact.path)
                .args(["--threshold", &threshold.to_string()])
                .env("TORCH_FORCE_WEIGHTS_ONLY_LOAD", "1"),
            Duration::from_secs(180),
            4 * 1024 * 1024,
        )?;
        let response: WorkerResponse = serde_json::from_slice(&result.stdout)?;
        if response.protocol_version != 1 {
            return Err(Error::Invalid("unsupported worker protocol version".into()));
        }
        let data = serde_json::to_string(&response.detections)?;
        let tx = self.db.unchecked_transaction()?;
        tx.execute("INSERT INTO inference_runs(dataset_id,video_hash,timestamp,model,torch_version,detections_json,artifact_id) VALUES ((SELECT id FROM datasets WHERE name=?1),?2,?3,?4,?5,?6,?7)",
            params![dataset, hash, timestamp, response.model, response.torch_version, data, artifact.id])?;
        let id = tx.last_insert_rowid();
        for detection in &response.detections {
            tx.execute("INSERT INTO annotations(inference_run_id,label,score,x1,y1,x2,y2) VALUES (?1,?2,?3,?4,?5,?6,?7)",
                params![id,detection.label,detection.score,detection.r#box[0],detection.r#box[1],detection.r#box[2],detection.r#box[3]])?;
        }
        tx.commit()?;
        Ok(InferenceRun {
            id,
            artifact_id: Some(artifact.id),
            dataset: dataset.into(),
            video_hash: hash.into(),
            timestamp,
            model: response.model,
            torch_version: response.torch_version,
            detections: response.detections,
        })
    }

    pub fn inference_runs(&self, dataset: &str, limit: u32) -> Result<Vec<InferenceRun>> {
        let _ = self.dataset(dataset)?;
        if limit == 0 || limit > 1000 {
            return Err(Error::Invalid("limit must be between 1 and 1000".into()));
        }
        let mut stmt = self.db.prepare("SELECT r.id,r.video_hash,r.timestamp,r.model,r.torch_version,r.detections_json,r.artifact_id FROM inference_runs r JOIN datasets d ON d.id=r.dataset_id WHERE d.name=?1 ORDER BY r.id DESC LIMIT ?2")?;
        let rows = stmt.query_map(params![dataset, limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, String>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, Option<i64>>(6)?,
            ))
        })?;
        rows.map(|row| {
            let (id, video_hash, timestamp, model, torch_version, json, artifact_id) = row?;
            Ok(InferenceRun {
                id,
                artifact_id,
                dataset: dataset.into(),
                video_hash,
                timestamp,
                model,
                torch_version,
                detections: serde_json::from_str(&json)?,
            })
        })
        .collect()
    }

    pub fn inference_run(&self, id: i64) -> Result<InferenceRun> {
        let row = self.db.query_row("SELECT r.id,d.name,r.video_hash,r.timestamp,r.model,r.torch_version,r.detections_json,r.artifact_id FROM inference_runs r JOIN datasets d ON d.id=r.dataset_id WHERE r.id=?1", [id], |r| Ok((r.get::<_,i64>(0)?, r.get::<_,String>(1)?, r.get::<_,String>(2)?, r.get::<_,f64>(3)?, r.get::<_,String>(4)?, r.get::<_,String>(5)?, r.get::<_,String>(6)?, r.get::<_,Option<i64>>(7)?))).optional()?
            .ok_or_else(|| Error::Invalid(format!("inference run not found: {id}")))?;
        Ok(InferenceRun {
            id: row.0,
            artifact_id: row.7,
            dataset: row.1,
            video_hash: row.2,
            timestamp: row.3,
            model: row.4,
            torch_version: row.5,
            detections: serde_json::from_str(&row.6)?,
        })
    }
}
