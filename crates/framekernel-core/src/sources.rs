use crate::{Error, Result, dataset::ImportReport, process, workspace::Workspace};
use std::{process::Command, time::Duration};

const LIMIT: u64 = 1024 * 1024 * 1024;
const VIDEO_FORMATS: [&str; 5] = ["mp4", "mov", "mkv", "avi", "webm"];

fn component(value: &str) -> bool {
    !value.is_empty()
        && value != "."
        && value != ".."
        && value
            .bytes()
            .all(|b| b.is_ascii_alphanumeric() || b"._-".contains(&b))
}

impl Workspace {
    /// Import media from an operator-configured rclone account.
    pub fn import_remote(
        &mut self,
        dataset: &str,
        remote: &str,
        prefix: &str,
    ) -> Result<ImportReport> {
        self.dataset(dataset)?;
        if !component(remote) || (!prefix.is_empty() && !prefix.split('/').all(component)) {
            return Err(Error::Invalid(
                "use a configured remote name and slash-separated path components".into(),
            ));
        }
        let stage = tempfile::tempdir()?;
        let mut copy = Command::new("rclone");
        copy.args([
            "copy",
            "--transfers",
            "1",
            "--checkers",
            "2",
            "--ignore-case",
            "--max-transfer",
            "1G",
            "--cutoff-mode",
            "hard",
        ]);
        for extension in VIDEO_FORMATS {
            copy.args(["--include", &format!("*.{extension}")]);
        }
        copy.arg("--")
            .arg(format!("{remote}:{prefix}"))
            .arg(stage.path());
        process::run(&mut copy, Duration::from_secs(1800), 1024 * 1024)?;
        self.import(dataset, stage.path())
    }

    /// Import an exact media file from a public dataset revision.
    pub fn import_hub_video(
        &mut self,
        dataset: &str,
        repo: &str,
        revision: &str,
        path: &str,
    ) -> Result<ImportReport> {
        self.dataset(dataset)?;
        let parts: Vec<_> = repo.split('/').collect();
        if parts.len() != 2
            || !parts.iter().all(|s| component(s))
            || revision.len() != 40
            || !revision.bytes().all(|b| b.is_ascii_hexdigit())
            || !path.split('/').all(component)
        {
            return Err(Error::Invalid(
                "expected owner/dataset, 40-character commit hash and relative media path".into(),
            ));
        }
        let filename = path.rsplit('/').next().unwrap_or("");
        if !filename
            .rsplit_once('.')
            .is_some_and(|(_, ext)| VIDEO_FORMATS.contains(&ext.to_lowercase().as_str()))
        {
            return Err(Error::Invalid("unsupported video extension".into()));
        }
        let stage = tempfile::tempdir()?;
        let local = stage.path().join(filename);
        let url = format!("https://huggingface.co/datasets/{repo}/resolve/{revision}/{path}");
        process::run(
            Command::new("curl")
                .args([
                    "--disable",
                    "--fail",
                    "--silent",
                    "--show-error",
                    "--location",
                    "--proto",
                    "=https",
                    "--proto-redir",
                    "=https",
                    "--max-filesize",
                    &LIMIT.to_string(),
                    "--output",
                ])
                .arg(&local)
                .arg(url),
            Duration::from_secs(600),
            65536,
        )?;
        self.import(dataset, &local)
    }
}

#[derive(serde::Deserialize, serde::Serialize)]
pub struct HubDataset {
    pub id: String,
    pub downloads: u64,
    pub tags: Vec<String>,
}

pub fn search_hub(query: &str, limit: u32) -> Result<Vec<HubDataset>> {
    if query.trim().is_empty() || query.len() > 256 || !(1..=100).contains(&limit) {
        return Err(Error::Invalid(
            "expected a query of 1–256 bytes and a limit of 1–100".into(),
        ));
    }
    let response = process::run(
        Command::new("curl").args([
            "--disable",
            "--silent",
            "--show-error",
            "--fail",
            "--get",
            "--data-urlencode",
            &format!("search={query}"),
            "--data-urlencode",
            &format!("limit={limit}"),
            "https://huggingface.co/api/datasets",
        ]),
        Duration::from_secs(30),
        2 * 1024 * 1024,
    )?;
    Ok(serde_json::from_slice(&response.stdout)?)
}
