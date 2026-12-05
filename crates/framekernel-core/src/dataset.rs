use crate::{Error, Result, video, workspace::Workspace};
use rusqlite::{OptionalExtension, params};
use serde::Serialize;
use sha2::{Digest, Sha256};
use std::{
    fs::File,
    io::{BufReader, Read, Write},
    path::Path,
};
use walkdir::WalkDir;

#[derive(Debug, Serialize)]
pub struct Dataset {
    pub name: String,
    pub version: i64,
    pub video_count: i64,
}

#[derive(Debug, Serialize)]
pub struct Video {
    pub hash: String,
    pub source_name: String,
    pub bytes: i64,
    pub duration: f64,
    pub width: i64,
    pub height: i64,
    pub codec: String,
    pub frame_rate: f64,
}

#[derive(Debug, Serialize)]
pub struct ImportReport {
    pub scanned: usize,
    pub imported: usize,
    pub already_present: usize,
    pub rejected: Vec<String>,
}

#[derive(Debug, Serialize)]
pub struct VerifyReport {
    pub checked: usize,
    pub missing: Vec<String>,
    pub mismatched: Vec<String>,
}

impl Workspace {
    pub fn create_dataset(&self, name: &str) -> Result<()> {
        validate_name(name)?;
        self.db
            .execute("INSERT INTO datasets(name) VALUES (?1)", [name])?;
        Ok(())
    }

    pub fn list_datasets(&self) -> Result<Vec<Dataset>> {
        let mut stmt = self.db.prepare("SELECT d.name,d.version,count(dv.video_hash) FROM datasets d LEFT JOIN dataset_videos dv ON d.id=dv.dataset_id GROUP BY d.id ORDER BY d.name")?;
        Ok(stmt
            .query_map([], |r| {
                Ok(Dataset {
                    name: r.get(0)?,
                    version: r.get(1)?,
                    video_count: r.get(2)?,
                })
            })?
            .collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn dataset(&self, name: &str) -> Result<Dataset> {
        validate_name(name)?;
        self.list_datasets()?
            .into_iter()
            .find(|d| d.name == name)
            .ok_or_else(|| Error::Invalid(format!("dataset not found: {name}")))
    }

    pub fn videos(&self, name: &str, limit: u32) -> Result<Vec<Video>> {
        validate_name(name)?;
        if limit == 0 || limit > 1000 {
            return Err(Error::Invalid("limit must be between 1 and 1000".into()));
        }
        let mut stmt = self.db.prepare("SELECT v.hash,dv.source_name,v.bytes,v.duration,v.width,v.height,v.codec,v.frame_rate FROM videos v JOIN dataset_videos dv ON v.hash=dv.video_hash JOIN datasets d ON d.id=dv.dataset_id WHERE d.name=?1 ORDER BY dv.source_name LIMIT ?2")?;
        let rows = stmt.query_map(params![name, limit], |r| {
            Ok(Video {
                hash: r.get(0)?,
                source_name: r.get(1)?,
                bytes: r.get(2)?,
                duration: r.get(3)?,
                width: r.get(4)?,
                height: r.get(5)?,
                codec: r.get(6)?,
                frame_rate: r.get(7)?,
            })
        })?;
        Ok(rows.collect::<std::result::Result<Vec<_>, _>>()?)
    }

    pub fn import(&mut self, name: &str, source: &Path) -> Result<ImportReport> {
        let _ = self.dataset(name)?;
        let source = source.canonicalize()?;
        let files: Vec<_> = if source.is_file() {
            vec![source.clone()]
        } else {
            WalkDir::new(&source)
                .follow_links(false)
                .into_iter()
                .filter_map(|entry| entry.ok())
                .filter(|entry| entry.file_type().is_file() && is_video(entry.path()))
                .map(|entry| entry.into_path())
                .collect()
        };
        let mut report = ImportReport {
            scanned: files.len(),
            imported: 0,
            already_present: 0,
            rejected: vec![],
        };
        for path in files {
            match self.import_one(name, &path) {
                Ok(true) => report.imported += 1,
                Ok(false) => report.already_present += 1,
                Err(e) => report.rejected.push(format!("{}: {e}", path.display())),
            }
        }
        Ok(report)
    }

    fn import_one(&mut self, name: &str, path: &Path) -> Result<bool> {
        let mut reader = BufReader::new(File::open(path)?);
        let mut staged = tempfile::NamedTempFile::new_in(self.root().join(".framekernel/objects"))?;
        let mut hasher = Sha256::new();
        let mut buffer = [0_u8; 64 * 1024];
        let mut bytes = 0_i64;
        loop {
            let n = reader.read(&mut buffer)?;
            if n == 0 {
                break;
            }
            hasher.update(&buffer[..n]);
            staged.write_all(&buffer[..n])?;
            bytes += n as i64;
        }
        staged.flush()?;
        staged.as_file().sync_all()?;
        let metadata = video::inspect(staged.path())?;
        let hash = hex::encode(hasher.finalize());
        let dest = self.object_path(&hash)?;
        std::fs::create_dir_all(
            dest.parent()
                .ok_or_else(|| Error::Invalid("invalid object path".into()))?,
        )?;
        if dest.exists() {
            if hash_file(&dest)? != hash {
                return Err(Error::Invalid(format!("stored object is corrupt: {hash}")));
            }
        } else if let Err(error) = staged.persist_noclobber(&dest)
            && (error.error.kind() != std::io::ErrorKind::AlreadyExists
                || hash_file(&dest)? != hash)
        {
            return Err(Error::Io(error.error));
        }
        let tx = self.db.transaction()?;
        tx.execute("INSERT OR IGNORE INTO videos(hash,bytes,duration,width,height,codec,frame_rate) VALUES (?1,?2,?3,?4,?5,?6,?7)",
            params![hash, bytes, metadata.duration, metadata.width, metadata.height, metadata.codec, metadata.frame_rate])?;
        let id: i64 = tx.query_row("SELECT id FROM datasets WHERE name=?1", [name], |r| {
            r.get(0)
        })?;
        let inserted = tx.execute("INSERT OR IGNORE INTO dataset_videos(dataset_id,video_hash,source_name) VALUES (?1,?2,?3)",
            params![id, hash, path.file_name().unwrap_or_default().to_string_lossy().as_ref()])? > 0;
        if inserted {
            tx.execute("UPDATE datasets SET version=version+1 WHERE id=?1", [id])?;
        }
        tx.commit()?;
        Ok(inserted)
    }

    pub fn verify_dataset(&self, name: &str) -> Result<VerifyReport> {
        let _ = self.dataset(name)?;
        let mut report = VerifyReport {
            checked: 0,
            missing: vec![],
            mismatched: vec![],
        };
        let mut stmt = self.db.prepare("SELECT dv.video_hash FROM dataset_videos dv JOIN datasets d ON d.id=dv.dataset_id WHERE d.name=?1 ORDER BY dv.video_hash")?;
        let hashes = stmt.query_map([name], |r| r.get::<_, String>(0))?;
        for hash in hashes {
            let hash = hash?;
            report.checked += 1;
            let path = self.object_path(&hash)?;
            if !path.is_file() {
                report.missing.push(hash);
                continue;
            }
            if hash_file(&path)? != hash {
                report.mismatched.push(hash);
            }
        }
        Ok(report)
    }

    pub fn export_jsonl(&self, name: &str, path: &Path) -> Result<usize> {
        let _ = self.dataset(name)?;
        let mut output = File::create(path)?;
        let mut count = 0;
        let mut stmt = self.db.prepare("SELECT v.hash,dv.source_name,v.bytes,v.duration,v.width,v.height,v.codec,v.frame_rate FROM videos v JOIN dataset_videos dv ON v.hash=dv.video_hash JOIN datasets d ON d.id=dv.dataset_id WHERE d.name=?1 ORDER BY dv.source_name")?;
        let rows = stmt.query_map([name], |r| {
            Ok(Video {
                hash: r.get(0)?,
                source_name: r.get(1)?,
                bytes: r.get(2)?,
                duration: r.get(3)?,
                width: r.get(4)?,
                height: r.get(5)?,
                codec: r.get(6)?,
                frame_rate: r.get(7)?,
            })
        })?;
        for video in rows {
            serde_json::to_writer(&mut output, &video?)?;
            output.write_all(b"\n")?;
            count += 1;
        }
        output.flush()?;
        Ok(count)
    }

    pub fn video_path(&self, dataset: &str, hash: &str) -> Result<std::path::PathBuf> {
        validate_name(dataset)?;
        let found: Option<String> = self.db.query_row("SELECT v.hash FROM videos v JOIN dataset_videos dv ON v.hash=dv.video_hash JOIN datasets d ON d.id=dv.dataset_id WHERE d.name=?1 AND v.hash=?2", params![dataset, hash], |r| r.get(0)).optional()?;
        let hash = found.ok_or_else(|| Error::Invalid("video not found in dataset".into()))?;
        let path = self.object_path(&hash)?;
        if !path.is_file() {
            return Err(Error::Invalid("video object is missing".into()));
        }
        Ok(path)
    }
}

fn validate_name(name: &str) -> Result<()> {
    if name.is_empty()
        || name.len() > 64
        || !name
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b == b'-' || b == b'_')
    {
        return Err(Error::Invalid(
            "dataset name must use 1-64 letters, numbers, hyphens or underscores".into(),
        ));
    }
    Ok(())
}
fn is_video(path: &Path) -> bool {
    path.extension().and_then(|s| s.to_str()).is_some_and(|s| {
        ["mp4", "mov", "avi", "mkv", "webm"].contains(&s.to_ascii_lowercase().as_str())
    })
}

fn hash_file(path: &Path) -> Result<String> {
    let mut reader = BufReader::new(File::open(path)?);
    let mut hasher = Sha256::new();
    let mut buffer = [0_u8; 64 * 1024];
    loop {
        let n = reader.read(&mut buffer)?;
        if n == 0 {
            break;
        }
        hasher.update(&buffer[..n]);
    }
    Ok(hex::encode(hasher.finalize()))
}
