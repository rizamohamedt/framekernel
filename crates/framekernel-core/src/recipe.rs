use crate::{Error, Result, process, video, workspace::Workspace};
use std::{fs, os::unix::fs::PermissionsExt, path::Path, process::Command, time::Duration};

const IMAGE: &str =
    "python@sha256:c5ba3deef00c7758561a0f03c26f44f10589263d40e732b8748e0d1f38f6dd89";

impl Workspace {
    pub fn run_frame_recipe(
        &self,
        dataset: &str,
        hash: &str,
        at: f64,
        recipe: &Path,
    ) -> Result<serde_json::Value> {
        let video = self.video_path(dataset, hash)?;
        if !recipe.is_file() || recipe.metadata()?.len() > (1 << 20) {
            return Err(Error::Invalid(
                "expected a Python recipe under 1 MiB".into(),
            ));
        }
        let stage = tempfile::tempdir()?;
        let input = stage.path().join("input");
        fs::create_dir(&input)?;
        fs::copy(recipe, input.join("recipe.py"))?;
        video::extract_frame(&video, at, &input.join("frame.jpg"))?;
        for entry in fs::read_dir(&input)? {
            fs::set_permissions(entry?.path(), fs::Permissions::from_mode(0o444))?;
        }
        fs::set_permissions(&input, fs::Permissions::from_mode(0o755))?;
        let input = input.canonicalize()?;
        let source = input
            .to_str()
            .filter(|v| !v.contains([',', '"']))
            .ok_or_else(|| Error::Invalid("unsupported staging path".into()))?;
        let cid = stage.path().join("cid");
        let result = process::run(
            Command::new("docker")
                .args(["run", "--rm", "--cidfile"])
                .arg(&cid)
                .args([
                    "--network=none",
                    "--read-only",
                    "--cap-drop=ALL",
                    "--security-opt=no-new-privileges",
                    "--user=65534:65534",
                    "--memory=256m",
                    "--memory-swap=256m",
                    "--cpus=1",
                    "--pids-limit=32",
                    "--log-driver=none",
                    "--mount",
                ])
                .arg(format!("type=bind,src={source},dst=/input,readonly"))
                .args([
                    IMAGE,
                    "timeout",
                    "-s",
                    "KILL",
                    "25",
                    "python",
                    "-I",
                    "-B",
                    "/input/recipe.py",
                    "/input/frame.jpg",
                ]),
            Duration::from_secs(90),
            65536,
        );
        if result.is_err()
            && let Ok(id) = fs::read_to_string(cid)
        {
            let id = id.trim();
            if id.len() == 64 && id.bytes().all(|c| c.is_ascii_hexdigit()) {
                let _ = process::run(
                    Command::new("docker").args(["rm", "-f", id]),
                    Duration::from_secs(10),
                    4096,
                );
            }
        }
        Ok(serde_json::from_slice(&result?.stdout)?)
    }
}
