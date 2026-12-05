use crate::{Error, Result, workspace::Workspace};
use rusqlite::params;
use serde::Serialize;

#[derive(Serialize)]
pub struct Section {
    pub id: i64,
    pub dataset: String,
    pub hash: String,
    pub label: String,
    pub start: f64,
    pub end: f64,
}

fn label(value: &str) -> Result<&str> {
    let value = value.trim();
    if value.is_empty() || value.len() > 120 || value.chars().any(char::is_control) {
        return Err(Error::Invalid(
            "label must contain 1–120 printable bytes".into(),
        ));
    }
    Ok(value)
}

impl Workspace {
    pub fn set_tag(
        &self,
        dataset: &str,
        hash: &str,
        tag: &str,
        present: bool,
    ) -> Result<Vec<String>> {
        let tag = label(tag)?;
        self.video_path(dataset, hash)?;
        let tx = self.db.unchecked_transaction()?;
        let sql = if present {
            "INSERT OR IGNORE INTO video_tags(dataset,hash,tag) VALUES(?,?,?)"
        } else {
            "DELETE FROM video_tags WHERE dataset=? AND hash=? AND tag=?"
        };
        tx.execute(sql, params![dataset, hash, tag])?;
        let tags = tx
            .prepare("SELECT tag FROM video_tags WHERE dataset=? AND hash=? ORDER BY tag")?
            .query_map(params![dataset, hash], |r| r.get(0))?
            .collect::<rusqlite::Result<Vec<_>>>()?;
        tx.commit()?;
        Ok(tags)
    }

    pub fn tagged_videos(
        &self,
        dataset: &str,
        tag: &str,
        after: &str,
        limit: u32,
    ) -> Result<Vec<String>> {
        self.dataset(dataset)?;
        if !(1..=1000).contains(&limit) {
            return Err(Error::Invalid("limit must be 1–1000".into()));
        }
        Ok(self.db.prepare("SELECT hash FROM video_tags WHERE dataset=? AND tag=? AND hash>? ORDER BY hash LIMIT ?")?
            .query_map(params![dataset,label(tag)?,after,limit],|r|r.get(0))?.collect::<rusqlite::Result<Vec<_>>>()?)
    }

    pub fn save_section(
        &self,
        dataset: &str,
        hash: &str,
        name: &str,
        start: f64,
        end: f64,
        id: Option<i64>,
    ) -> Result<Section> {
        self.video_path(dataset, hash)?;
        let name = label(name)?;
        let duration: f64 =
            self.db
                .query_row("SELECT duration FROM videos WHERE hash=?", [hash], |r| {
                    r.get(0)
                })?;
        if !(start.is_finite() && end.is_finite() && start >= 0. && end > start && end <= duration)
        {
            return Err(Error::Invalid(
                "section must fall within the video duration".into(),
            ));
        }
        let id = if let Some(id) = id {
            if self.db.execute(
                "UPDATE sections SET label=?,start=?,end=? WHERE id=? AND dataset=? AND hash=?",
                params![name, start, end, id, dataset, hash],
            )? == 0
            {
                return Err(Error::Invalid(
                    "section does not belong to this video".into(),
                ));
            }
            id
        } else {
            self.db.execute(
                "INSERT INTO sections(dataset,hash,label,start,end) VALUES(?,?,?,?,?)",
                params![dataset, hash, name, start, end],
            )?;
            self.db.last_insert_rowid()
        };
        self.section(id)
    }
    pub fn section(&self, id: i64) -> Result<Section> {
        Ok(self.db.query_row(
            "SELECT id,dataset,hash,label,start,end FROM sections WHERE id=?",
            [id],
            section_row,
        )?)
    }
    pub fn sections(
        &self,
        dataset: &str,
        hash: &str,
        after: i64,
        limit: u32,
    ) -> Result<Vec<Section>> {
        self.video_path(dataset, hash)?;
        if !(1..=1000).contains(&limit) {
            return Err(Error::Invalid("limit must be 1–1000".into()));
        }
        Ok(self.db.prepare("SELECT id,dataset,hash,label,start,end FROM sections WHERE dataset=? AND hash=? AND id>? ORDER BY id LIMIT ?")?.query_map(params![dataset,hash,after,limit],section_row)?.collect::<rusqlite::Result<Vec<_>>>()?)
    }
    pub fn clip_section(&self, id: i64) -> Result<crate::artifacts::Artifact> {
        let s = self.section(id)?;
        self.clip_artifact(&s.dataset, &s.hash, s.start, s.end)
    }
}

fn section_row(row: &rusqlite::Row<'_>) -> rusqlite::Result<Section> {
    Ok(Section {
        id: row.get(0)?,
        dataset: row.get(1)?,
        hash: row.get(2)?,
        label: row.get(3)?,
        start: row.get(4)?,
        end: row.get(5)?,
    })
}
