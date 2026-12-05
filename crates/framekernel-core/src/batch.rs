use crate::{Error, Result, tracking::Tracker, workspace::Workspace};
use rusqlite::params;
use serde_json::{Value, json};
use std::path::Path;

impl Workspace {
    pub fn estimate_batch(
        &self,
        dataset: &str,
        interval: f64,
        price_per_sample: Option<f64>,
    ) -> Result<Value> {
        if !(0.001..=86400.).contains(&interval)
            || price_per_sample.is_some_and(|p| !p.is_finite() || p < 0.)
        {
            return Err(Error::Invalid(
                "invalid interval or price per sample".into(),
            ));
        }
        self.dataset(dataset)?;
        let mut stmt = self.db.prepare("SELECT v.duration FROM videos v JOIN dataset_videos m ON v.hash=m.video_hash JOIN datasets d ON d.id=m.dataset_id WHERE d.name=?")?;
        let mut videos = 0u64;
        let mut samples = 0u64;
        for duration in stmt.query_map([dataset], |r| r.get::<_, f64>(0))? {
            let duration = duration?;
            let mut count = (duration / interval).ceil() as u64;
            if count > 0 && (count - 1) as f64 * interval >= duration {
                count -= 1;
            }
            if (count as f64 * interval) < duration {
                count = count.saturating_add(1);
            }
            samples = samples
                .checked_add(count)
                .ok_or_else(|| Error::Invalid("sample count overflow".into()))?;
            videos += 1;
        }
        Ok(
            json!({"videos":videos,"samples":samples,"interval":interval,"price_per_sample":price_per_sample,"estimated_cost":price_per_sample.map(|p|p*samples as f64)}),
        )
    }

    pub fn queue_batch(&self, dataset: &str, interval: f64, threshold: f64) -> Result<i64> {
        if !(0.001..=86400.).contains(&interval) || !(0.0..=1.).contains(&threshold) {
            return Err(Error::Invalid(
                "interval must be 0.001–86400 seconds and threshold 0–1".into(),
            ));
        }
        self.dataset(dataset)?;
        let tx = self.db.unchecked_transaction()?;
        tx.execute(
            "INSERT INTO batches(dataset,interval,threshold,state) VALUES(?,?,?,'queued')",
            params![dataset, interval, threshold],
        )?;
        let id = tx.last_insert_rowid();
        tx.execute("INSERT INTO batch_inputs SELECT ?,v.hash,v.duration FROM videos v JOIN dataset_videos m ON m.video_hash=v.hash JOIN datasets d ON m.dataset_id=d.id WHERE d.name=?",params![id,dataset])?;
        tx.commit()?;
        Ok(id)
    }

    pub fn execute_batch(&self, id: i64, python: &Path) -> Result<()> {
        if self.db.execute(
            "UPDATE batches SET state='running' WHERE id=? AND state='queued'",
            [id],
        )? != 1
        {
            return Err(Error::Invalid("batch missing or already claimed".into()));
        }
        let result = self.analyze_inputs(id, python);
        let error = result.as_ref().err().map(ToString::to_string);
        self.db.execute(
            "UPDATE batches SET state=?,error=? WHERE id=?",
            params![
                if result.is_ok() { "complete" } else { "failed" },
                error,
                id
            ],
        )?;
        result
    }

    fn analyze_inputs(&self, id: i64, python: &Path) -> Result<()> {
        let (dataset, interval, threshold): (String, f64, f64) = self.db.query_row(
            "SELECT dataset,interval,threshold FROM batches WHERE id=?",
            [id],
            |r| Ok((r.get(0)?, r.get(1)?, r.get(2)?)),
        )?;
        let mut stmt = self
            .db
            .prepare("SELECT hash,duration FROM batch_inputs WHERE batch=? ORDER BY hash")?;
        let inputs = stmt.query_map([id], |r| Ok((r.get::<_, String>(0)?, r.get::<_, f64>(1)?)))?;
        for input in inputs {
            let (hash, duration) = input?;
            let mut tracker = Tracker::default();
            for index in 0_u64.. {
                let at = index as f64 * interval;
                if at >= duration {
                    break;
                }
                let run = self.infer(&dataset, &hash, at, threshold, python)?;
                let ids = tracker.update(&run.detections);
                self.db.execute(
                    "INSERT INTO batch_frames(batch,run,tracks) VALUES(?,?,?)",
                    params![id, run.id, serde_json::to_string(&ids)?],
                )?;
            }
        }
        Ok(())
    }

    pub fn batch_status(&self, id: i64) -> Result<Value> {
        Ok(self.db.query_row("SELECT dataset,state,error,(SELECT count(*) FROM batch_inputs WHERE batch=b.id),(SELECT count(*) FROM batch_frames WHERE batch=b.id) FROM batches b WHERE id=?",[id],|r|Ok(json!({"id":id,"dataset":r.get::<_,String>(0)?,"state":r.get::<_,String>(1)?,"error":r.get::<_,Option<String>>(2)?,"videos":r.get::<_,i64>(3)?,"frames":r.get::<_,i64>(4)?})))?)
    }
    pub fn batch_results(&self, id: i64, after: i64, limit: u32) -> Result<Vec<Value>> {
        if !(1..=100).contains(&limit) {
            return Err(Error::Invalid("limit must be 1–100".into()));
        }
        self.batch_status(id)?;
        let mut stmt = self.db.prepare(
            "SELECT run,tracks FROM batch_frames WHERE batch=? AND run>? ORDER BY run LIMIT ?",
        )?;
        let rows = stmt.query_map(params![id, after, limit], |r| {
            Ok((r.get::<_, i64>(0)?, r.get::<_, String>(1)?))
        })?;
        rows.map(|row|{
            let (run,tracks)=row?;
            let run=self.inference_run(run)?;
            let ids:Vec<u64>=serde_json::from_str(&tracks)?;
            let objects:Vec<_>=ids.into_iter().zip(run.detections).map(|(track_id,detection)|json!({"track_id":track_id,"detection":detection})).collect();
            Ok(json!({"run":run.id,"hash":run.video_hash,"timestamp":run.timestamp,"artifact_id":run.artifact_id,"objects":objects}))
        }).collect()
    }
}
