use crate::{Error, Result, workspace::Workspace};
use rusqlite::params;
use serde::Serialize;
use std::{fs::File, io::Write, path::Path};

#[derive(Debug, Serialize)]
pub struct Annotation {
    pub id: i64,
    pub inference_run_id: i64,
    pub video_hash: String,
    pub timestamp: f64,
    pub label: String,
    pub score: f64,
    pub r#box: [f64; 4],
}

impl Workspace {
    pub fn export_annotations_jsonl(&self, dataset: &str, output: &Path) -> Result<usize> {
        let _ = self.dataset(dataset)?;
        let mut file = File::create(output)?;
        let mut stmt = self.db.prepare("SELECT a.id,a.inference_run_id,r.video_hash,r.timestamp,a.label,a.score,a.x1,a.y1,a.x2,a.y2 FROM annotations a JOIN inference_runs r ON r.id=a.inference_run_id JOIN datasets d ON d.id=r.dataset_id WHERE d.name=?1 ORDER BY a.id")?;
        let rows = stmt.query_map([dataset], |r| {
            Ok(Annotation {
                id: r.get(0)?,
                inference_run_id: r.get(1)?,
                video_hash: r.get(2)?,
                timestamp: r.get(3)?,
                label: r.get(4)?,
                score: r.get(5)?,
                r#box: [r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?],
            })
        })?;
        let mut count = 0;
        for annotation in rows {
            serde_json::to_writer(&mut file, &annotation?)?;
            file.write_all(b"\n")?;
            count += 1;
        }
        file.flush()?;
        Ok(count)
    }

    pub fn find_annotations(
        &self,
        dataset: &str,
        label: &str,
        min_score: f64,
        limit: u32,
    ) -> Result<Vec<Annotation>> {
        let _ = self.dataset(dataset)?;
        if label.is_empty() || label.len() > 100 {
            return Err(Error::Invalid("label must be 1-100 characters".into()));
        }
        if !min_score.is_finite() || !(0.0..=1.0).contains(&min_score) {
            return Err(Error::Invalid("min_score must be between 0 and 1".into()));
        }
        if limit == 0 || limit > 1000 {
            return Err(Error::Invalid("limit must be between 1 and 1000".into()));
        }
        let mut stmt = self.db.prepare("SELECT a.id,a.inference_run_id,r.video_hash,r.timestamp,a.label,a.score,a.x1,a.y1,a.x2,a.y2 FROM annotations a JOIN inference_runs r ON r.id=a.inference_run_id JOIN datasets d ON d.id=r.dataset_id WHERE d.name=?1 AND a.label=?2 AND a.score>=?3 ORDER BY a.score DESC,a.id LIMIT ?4")?;
        let rows = stmt.query_map(params![dataset, label, min_score, limit], |r| {
            Ok(Annotation {
                id: r.get(0)?,
                inference_run_id: r.get(1)?,
                video_hash: r.get(2)?,
                timestamp: r.get(3)?,
                label: r.get(4)?,
                score: r.get(5)?,
                r#box: [r.get(6)?, r.get(7)?, r.get(8)?, r.get(9)?],
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }
}
