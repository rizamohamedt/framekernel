use crate::{Error, Result, video, workspace::Workspace};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use std::path::PathBuf;

#[derive(Debug, Serialize)]
pub struct Artifact {
    pub id: i64,
    pub video_hash: String,
    pub timestamp: f64,
    pub end_timestamp: Option<f64>,
    pub kind: String,
    pub path: PathBuf,
    pub bytes: u64,
}

impl Workspace {
    pub fn extract_frame_artifact(
        &self,
        dataset: &str,
        hash: &str,
        timestamp: f64,
    ) -> Result<Artifact> {
        let video_path = self.video_path(dataset, hash)?;
        let artifact = tempfile::Builder::new()
            .prefix("frame-")
            .suffix(".jpg")
            .tempfile_in(self.root().join(".framekernel/artifacts"))?;
        video::extract_frame(&video_path, timestamp, artifact.path())?;
        let path = artifact.path().to_path_buf();
        let bytes = path.metadata()?.len();
        artifact.keep().map_err(|e| Error::Io(e.error))?;
        let name = path
            .file_name()
            .ok_or_else(|| Error::Invalid("invalid artifact path".into()))?
            .to_string_lossy()
            .into_owned();
        self.db.execute("INSERT INTO artifacts(video_hash,timestamp,kind,filename,bytes) VALUES (?1,?2,'frame',?3,?4)", params![hash,timestamp,name,bytes as i64])?;
        Ok(Artifact {
            id: self.db.last_insert_rowid(),
            video_hash: hash.into(),
            timestamp,
            end_timestamp: None,
            kind: "frame".into(),
            path,
            bytes,
        })
    }

    pub fn clip_artifact(
        &self,
        dataset: &str,
        hash: &str,
        start: f64,
        end: f64,
    ) -> Result<Artifact> {
        let video_path = self.video_path(dataset, hash)?;
        let artifact = tempfile::Builder::new()
            .prefix("clip-")
            .suffix(".mp4")
            .tempfile_in(self.root().join(".framekernel/artifacts"))?;
        video::clip(&video_path, start, end, artifact.path())?;
        let path = artifact.path().to_path_buf();
        let bytes = path.metadata()?.len();
        artifact.keep().map_err(|e| Error::Io(e.error))?;
        let name = path
            .file_name()
            .ok_or_else(|| Error::Invalid("invalid artifact path".into()))?
            .to_string_lossy()
            .into_owned();
        self.db.execute("INSERT INTO artifacts(video_hash,timestamp,end_timestamp,kind,filename,bytes) VALUES (?1,?2,?3,'clip',?4,?5)", params![hash,start,end,name,bytes as i64])?;
        Ok(Artifact {
            id: self.db.last_insert_rowid(),
            video_hash: hash.into(),
            timestamp: start,
            end_timestamp: Some(end),
            kind: "clip".into(),
            path,
            bytes,
        })
    }

    pub fn artifacts(&self, limit: u32) -> Result<Vec<Artifact>> {
        if limit == 0 || limit > 1000 {
            return Err(Error::Invalid("limit must be between 1 and 1000".into()));
        }
        let mut stmt = self.db.prepare("SELECT id,video_hash,timestamp,end_timestamp,kind,filename,bytes FROM artifacts ORDER BY id DESC LIMIT ?1")?;
        let rows = stmt.query_map([limit], |r| {
            Ok((
                r.get::<_, i64>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
                r.get::<_, Option<f64>>(3)?,
                r.get::<_, String>(4)?,
                r.get::<_, String>(5)?,
                r.get::<_, i64>(6)?,
            ))
        })?;
        rows.map(|row| {
            let (id, video_hash, timestamp, end_timestamp, kind, filename, bytes) = row?;
            Ok(Artifact {
                id,
                video_hash,
                timestamp,
                end_timestamp,
                kind,
                path: self.artifact_path(&filename)?,
                bytes: bytes as u64,
            })
        })
        .collect()
    }

    pub fn artifact(&self, id: i64) -> Result<Artifact> {
        let row = self
            .db
            .query_row(
                "SELECT video_hash,timestamp,end_timestamp,kind,filename,bytes FROM artifacts WHERE id=?1",
                [id],
                |r| {
                    Ok((
                        r.get::<_, String>(0)?,
                        r.get::<_, f64>(1)?,
                        r.get::<_, Option<f64>>(2)?,
                        r.get::<_, String>(3)?,
                        r.get::<_, String>(4)?,
                        r.get::<_, i64>(5)?,
                    ))
                },
            )
            .optional()?
            .ok_or_else(|| Error::Invalid(format!("artifact not found: {id}")))?;
        Ok(Artifact {
            id,
            video_hash: row.0,
            timestamp: row.1,
            end_timestamp: row.2,
            kind: row.3,
            path: self.artifact_path(&row.4)?,
            bytes: row.5 as u64,
        })
    }

    fn artifact_path(&self, filename: &str) -> Result<PathBuf> {
        if filename.is_empty()
            || filename.contains('/')
            || filename.contains('\\')
            || filename == "."
            || filename == ".."
        {
            return Err(Error::Invalid("invalid artifact filename".into()));
        }
        Ok(self.root().join(".framekernel/artifacts").join(filename))
    }
}
