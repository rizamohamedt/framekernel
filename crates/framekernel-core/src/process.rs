use crate::{Error, Result};
use std::{
    io::Read,
    process::{Command, Stdio},
    thread,
    time::Duration,
};
use wait_timeout::ChildExt;

#[derive(Debug)]
pub struct ProcessOutput {
    pub stdout: Vec<u8>,
    pub stderr: Vec<u8>,
}

fn capture(
    mut reader: impl Read + Send + 'static,
    limit: usize,
) -> thread::JoinHandle<(Vec<u8>, bool)> {
    thread::spawn(move || {
        let mut output = Vec::new();
        let mut overflow = false;
        let mut chunk = [0_u8; 8192];
        while let Ok(n) = reader.read(&mut chunk) {
            if n == 0 {
                break;
            }
            let remaining = limit.saturating_sub(output.len());
            output.extend_from_slice(&chunk[..n.min(remaining)]);
            if n > remaining {
                overflow = true;
            }
        }
        (output, overflow)
    })
}

pub fn run(command: &mut Command, timeout: Duration, output_limit: usize) -> Result<ProcessOutput> {
    let mut child = command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()?;
    let stdout = capture(
        child
            .stdout
            .take()
            .ok_or_else(|| Error::Video("missing stdout pipe".into()))?,
        output_limit,
    );
    let stderr = capture(
        child
            .stderr
            .take()
            .ok_or_else(|| Error::Video("missing stderr pipe".into()))?,
        output_limit,
    );
    let status = match child.wait_timeout(timeout)? {
        Some(status) => status,
        None => {
            child.kill()?;
            child.wait()?;
            let _ = stdout.join();
            let _ = stderr.join();
            return Err(Error::Video(format!(
                "process timed out after {} seconds",
                timeout.as_secs()
            )));
        }
    };
    let (stdout, stdout_overflow) = stdout
        .join()
        .map_err(|_| Error::Video("stdout reader failed".into()))?;
    let (stderr, stderr_overflow) = stderr
        .join()
        .map_err(|_| Error::Video("stderr reader failed".into()))?;
    if stdout_overflow || stderr_overflow {
        return Err(Error::Video("process output exceeded limit".into()));
    }
    if !status.success() {
        return Err(Error::Video(
            String::from_utf8_lossy(&stderr).trim().to_string(),
        ));
    }
    Ok(ProcessOutput { stdout, stderr })
}
