use crate::{Error, Result, workspace::Workspace};
use rusqlite::params;
use serde_json::{Value, json};
use std::{
    fs::File,
    io::{BufWriter, Write},
    path::Path,
};

fn escape(s: &str) -> String {
    s.replace('&', "&amp;")
        .replace('<', "&lt;")
        .replace('>', "&gt;")
        .replace('"', "&quot;")
}

impl Workspace {
    /// Create a portable archive of the selected videos and the metadata visible at export time.
    pub fn export_snapshot(
        &self,
        dataset: &str,
        tag: Option<&str>,
        output: &Path,
    ) -> Result<Value> {
        let parent = output
            .parent()
            .filter(|p| !p.as_os_str().is_empty())
            .unwrap_or(Path::new("."));
        let output_file = tempfile::NamedTempFile::new_in(parent)?;
        let tmp = tempfile::tempdir()?;
        let mut manifest = BufWriter::new(File::create(tmp.path().join("records.jsonl"))?);
        let mut review = BufWriter::new(File::create(tmp.path().join("index.html"))?);
        let tx = self.db.unchecked_transaction()?;
        let summary = self.dataset(dataset)?;
        writeln!(
            review,
            "<!doctype html><meta charset=utf-8><meta name=viewport content='width=device-width,initial-scale=1'><title>{0} | Framekernel</title><style>body{{font:1rem system-ui;max-width:60rem;margin:2rem auto;padding:0 1rem}}video{{max-width:100%;width:32rem}}details{{padding:.6rem;border-bottom:1px solid gray}}</style><h1>{0}</h1><p>Dataset version {1}</p>",
            escape(dataset),
            summary.version
        )?;
        let mut archive = tar::Builder::new(output_file.as_file());
        let mut count = 0;
        let mut stmt=tx.prepare("SELECT v.hash,m.source_name,v.duration FROM videos v JOIN dataset_videos m ON m.video_hash=v.hash JOIN datasets d ON d.id=m.dataset_id WHERE d.name=?1 AND (?2 IS NULL OR EXISTS(SELECT 1 FROM video_tags t WHERE t.dataset=d.name AND t.hash=v.hash AND t.tag=?2)) ORDER BY v.hash")?;
        let videos = stmt.query_map(params![dataset, tag], |r| {
            Ok((
                r.get::<_, String>(0)?,
                r.get::<_, String>(1)?,
                r.get::<_, f64>(2)?,
            ))
        })?;
        for video in videos {
            let (hash, name, duration) = video?;
            let ext = Path::new(&name)
                .extension()
                .and_then(|s| s.to_str())
                .unwrap_or("")
                .to_ascii_lowercase();
            let ext = match ext.as_str() {
                "mp4" | "mov" | "webm" | "mkv" | "avi" => ext.as_str(),
                _ => "bin",
            };
            let member = format!("videos/{hash}.{ext}");
            archive.append_path_with_name(self.video_path(dataset, &hash)?, &member)?;
            writeln!(
                manifest,
                "{}",
                json!({"type":"video","hash":hash,"name":name,"path":member,"duration":duration})
            )?;
            writeln!(
                review,
                "<details><summary>{} ({:.2} s)</summary><video controls preload=none src='{}'></video>",
                escape(&name),
                duration,
                member
            )?;
            let mut tags =
                tx.prepare("SELECT tag FROM video_tags WHERE dataset=? AND hash=? ORDER BY tag")?;
            for item in tags.query_map(params![dataset, hash], |r| r.get::<_, String>(0))? {
                let item = item?;
                writeln!(manifest, "{}", json!({"type":"tag","hash":hash,"tag":item}))?;
                writeln!(review, "<span>{} </span>", escape(&item))?;
            }
            let mut after = 0;
            loop {
                let page = self.sections(dataset, &hash, after, 100)?;
                if page.is_empty() {
                    break;
                }
                for section in page {
                    after = section.id;
                    writeln!(
                        review,
                        "<p><a href='{}#t={},{}'>{}</a> · {:.2}–{:.2} s</p>",
                        member,
                        section.start,
                        section.end,
                        escape(&section.label),
                        section.start,
                        section.end
                    )?;
                    writeln!(manifest, "{}", json!({"type":"section","section":section}))?;
                }
            }
            let mut anns=tx.prepare("SELECT a.id,a.label,a.score,a.x1,a.y1,a.x2,a.y2,r.timestamp,r.model,r.id FROM annotations a JOIN inference_runs r ON r.id=a.inference_run_id JOIN datasets d ON d.id=r.dataset_id WHERE d.name=? AND r.video_hash=? ORDER BY a.id")?;
            for ann in anns.query_map(params![dataset,hash],|r| Ok(json!({"type":"detection","hash":hash,"id":r.get::<_,i64>(0)?,"label":r.get::<_,String>(1)?,"score":r.get::<_,f64>(2)?,"box":[r.get::<_,f64>(3)?,r.get::<_,f64>(4)?,r.get::<_,f64>(5)?,r.get::<_,f64>(6)?],"timestamp":r.get::<_,f64>(7)?,"model":r.get::<_,String>(8)?,"run":r.get::<_,i64>(9)?})))? {writeln!(manifest,"{}",ann?)?;}
            writeln!(review, "</details>")?;
            count += 1;
        }
        drop(stmt);
        tx.commit()?;
        manifest.flush()?;
        review.flush()?;
        let info = json!({"format":1,"dataset":dataset,"membership_version":summary.version,"tag":tag,"videos":count});
        std::fs::write(
            tmp.path().join("snapshot.json"),
            serde_json::to_vec_pretty(&info)?,
        )?;
        for name in ["records.jsonl", "index.html", "snapshot.json"] {
            archive.append_path_with_name(tmp.path().join(name), name)?;
        }
        archive.finish()?;
        drop(archive);
        output_file.as_file().sync_all()?;
        output_file
            .persist_noclobber(output)
            .map_err(|e| Error::Io(e.error))?;
        Ok(info)
    }
}
