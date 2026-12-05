use crate::{Error, Result};
use rusqlite::Connection;
use std::path::{Path, PathBuf};

pub struct Workspace {
    root: PathBuf,
    pub(crate) db: Connection,
}

impl Workspace {
    pub fn init(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().canonicalize()?;
        let state = root.join(".framekernel");
        std::fs::create_dir_all(state.join("objects"))?;
        std::fs::create_dir_all(state.join("artifacts"))?;
        let db = Connection::open(state.join("metadata.db"))?;
        db.execute_batch("PRAGMA foreign_keys = ON; PRAGMA journal_mode = WAL;
            CREATE TABLE IF NOT EXISTS datasets (
                id INTEGER PRIMARY KEY, name TEXT NOT NULL UNIQUE, version INTEGER NOT NULL DEFAULT 0,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE IF NOT EXISTS videos (
                hash TEXT PRIMARY KEY, bytes INTEGER NOT NULL, duration REAL NOT NULL,
                width INTEGER NOT NULL, height INTEGER NOT NULL, codec TEXT NOT NULL,
                frame_rate REAL NOT NULL, imported_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            CREATE TABLE IF NOT EXISTS dataset_videos (
                dataset_id INTEGER NOT NULL REFERENCES datasets(id) ON DELETE CASCADE,
                video_hash TEXT NOT NULL REFERENCES videos(hash), source_name TEXT NOT NULL,
                PRIMARY KEY(dataset_id, video_hash)
            );
            CREATE INDEX IF NOT EXISTS dataset_videos_by_hash ON dataset_videos(video_hash);
            CREATE TABLE IF NOT EXISTS video_tags(dataset TEXT REFERENCES datasets(name),hash TEXT REFERENCES videos(hash),tag TEXT NOT NULL,PRIMARY KEY(dataset,tag,hash));
            CREATE TABLE IF NOT EXISTS sections(id INTEGER PRIMARY KEY,dataset TEXT REFERENCES datasets(name),hash TEXT REFERENCES videos(hash),label TEXT NOT NULL,start REAL NOT NULL,end REAL NOT NULL);
            CREATE TABLE IF NOT EXISTS section_predictions(section INTEGER PRIMARY KEY REFERENCES sections(id),experiment TEXT NOT NULL,interval REAL NOT NULL,threshold REAL NOT NULL);
            CREATE INDEX IF NOT EXISTS sections_by_video ON sections(dataset,hash,id);
            CREATE TABLE IF NOT EXISTS inference_runs (
                id INTEGER PRIMARY KEY, dataset_id INTEGER NOT NULL REFERENCES datasets(id),
                video_hash TEXT NOT NULL REFERENCES videos(hash), timestamp REAL NOT NULL,
                model TEXT NOT NULL, torch_version TEXT NOT NULL, detections_json TEXT NOT NULL,
                created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
            CREATE INDEX IF NOT EXISTS inference_runs_by_dataset ON inference_runs(dataset_id,id);
            CREATE TABLE IF NOT EXISTS annotations (
                id INTEGER PRIMARY KEY, inference_run_id INTEGER NOT NULL REFERENCES inference_runs(id) ON DELETE CASCADE,
                label TEXT NOT NULL, score REAL NOT NULL, x1 REAL NOT NULL, y1 REAL NOT NULL,
                x2 REAL NOT NULL, y2 REAL NOT NULL
            );
            CREATE INDEX IF NOT EXISTS annotations_by_label ON annotations(label,score);
            CREATE TABLE IF NOT EXISTS batches(id INTEGER PRIMARY KEY,dataset TEXT NOT NULL,interval REAL NOT NULL,threshold REAL NOT NULL,state TEXT NOT NULL,error TEXT);
            CREATE TABLE IF NOT EXISTS batch_inputs(batch INTEGER REFERENCES batches(id),hash TEXT REFERENCES videos(hash),duration REAL NOT NULL,PRIMARY KEY(batch,hash));
            CREATE TABLE IF NOT EXISTS batch_frames(batch INTEGER REFERENCES batches(id),run INTEGER REFERENCES inference_runs(id),tracks TEXT NOT NULL,PRIMARY KEY(batch,run));
            CREATE TABLE IF NOT EXISTS artifacts (
                id INTEGER PRIMARY KEY, video_hash TEXT NOT NULL REFERENCES videos(hash),
                timestamp REAL NOT NULL, kind TEXT NOT NULL, filename TEXT NOT NULL UNIQUE,
                bytes INTEGER NOT NULL, created_at TEXT NOT NULL DEFAULT CURRENT_TIMESTAMP
            );
        ")?;
        let has_artifact_id = db
            .prepare("PRAGMA table_info(inference_runs)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<std::result::Result<Vec<_>, _>>()?
            .iter()
            .any(|name| name == "artifact_id");
        if !has_artifact_id {
            db.execute("ALTER TABLE inference_runs ADD COLUMN artifact_id INTEGER REFERENCES artifacts(id)", [])?;
        }
        let has_end_timestamp = db
            .prepare("PRAGMA table_info(artifacts)")?
            .query_map([], |row| row.get::<_, String>(1))?
            .collect::<std::result::Result<Vec<_>, _>>()?
            .iter()
            .any(|name| name == "end_timestamp");
        if !has_end_timestamp {
            db.execute("ALTER TABLE artifacts ADD COLUMN end_timestamp REAL", [])?;
        }
        Ok(Self { root, db })
    }

    pub fn open(root: impl AsRef<Path>) -> Result<Self> {
        let root = root.as_ref().canonicalize()?;
        if !root.join(".framekernel/metadata.db").is_file() {
            return Err(Error::Invalid(
                "workspace not initialized; run framekernel init".into(),
            ));
        }
        Self::init(root)
    }

    pub fn root(&self) -> &Path {
        &self.root
    }

    pub fn object_path(&self, hash: &str) -> Result<PathBuf> {
        if hash.len() != 64 || !hash.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err(Error::Invalid("invalid object hash".into()));
        }
        Ok(self
            .root
            .join(".framekernel/objects")
            .join(&hash[..2])
            .join(hash))
    }
}
