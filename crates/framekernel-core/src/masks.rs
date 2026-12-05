use crate::{Error, Result, artifacts::Artifact, process, video, workspace::Workspace};
use rusqlite::params;
use std::{path::Path, process::Command, time::Duration};
impl Workspace {
    pub fn segment_frame(
        &self,
        dataset: &str,
        hash: &str,
        at: f64,
        threshold: f64,
        python: &Path,
    ) -> Result<Artifact> {
        if !(0.0..=1.0).contains(&threshold) {
            return Err(Error::Invalid("threshold must be 0–1".into()));
        }
        let input = self.video_path(dataset, hash)?;
        let temp = tempfile::tempdir()?;
        let frame = temp.path().join("frame.jpg");
        video::extract_frame(&input, at, &frame)?;
        let script = temp.path().join("masks.py");
        std::fs::write(&script, include_str!("../../../workers/python/masks.py"))?;
        std::fs::write(
            temp.path().join("weights.py"),
            include_str!("../../../workers/python/weights.py"),
        )?;
        let output = tempfile::Builder::new()
            .prefix("masks-")
            .suffix(".zip")
            .tempfile_in(self.root().join(".framekernel/artifacts"))?;
        process::run(
            Command::new(python)
                .arg(script)
                .arg(frame)
                .arg(output.path())
                .arg(threshold.to_string()),
            Duration::from_secs(300),
            65536,
        )?;
        let filename = output.path().file_name().unwrap().to_string_lossy();
        let tx = self.db.unchecked_transaction()?;
        tx.execute("INSERT INTO artifacts(video_hash,timestamp,kind,filename,bytes) VALUES(?,?,'masks',?,?)",params![hash,at,filename,output.as_file().metadata()?.len() as i64])?;
        let id = tx.last_insert_rowid();
        let (_, path) = output.keep().map_err(|e| Error::Io(e.error))?;
        if let Err(err) = tx.commit() {
            std::fs::remove_file(path)?;
            return Err(err.into());
        }
        self.artifact(id)
    }
}
