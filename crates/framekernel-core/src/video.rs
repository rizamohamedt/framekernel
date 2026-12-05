use crate::{Error, Result};
use serde::{Deserialize, Serialize};
use std::path::Path;
use std::process::Command;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct VideoMetadata {
    pub duration: f64,
    pub width: u32,
    pub height: u32,
    pub codec: String,
    pub frame_rate: f64,
}

#[derive(Deserialize)]
struct Probe {
    streams: Vec<Stream>,
    format: Format,
}
#[derive(Deserialize)]
struct Stream {
    codec_type: Option<String>,
    codec_name: Option<String>,
    width: Option<u32>,
    height: Option<u32>,
    avg_frame_rate: Option<String>,
    r_frame_rate: Option<String>,
}
#[derive(Deserialize)]
struct Format {
    duration: Option<String>,
}

fn run(mut command: Command) -> Result<Vec<u8>> {
    let output = command.output()?;
    if !output.status.success() {
        return Err(Error::Video(
            String::from_utf8_lossy(&output.stderr).trim().to_string(),
        ));
    }
    Ok(output.stdout)
}

fn rate(s: &str) -> Option<f64> {
    let (a, b) = s.split_once('/')?;
    let b: f64 = b.parse().ok()?;
    if b == 0.0 {
        return None;
    }
    let value = a.parse::<f64>().ok()? / b;
    value.is_finite().then_some(value)
}

pub fn inspect(path: &Path) -> Result<VideoMetadata> {
    if !path.is_file() {
        return Err(Error::Invalid(format!("not a file: {}", path.display())));
    }
    let mut command = Command::new("ffprobe");
    command
        .args([
            "-v",
            "error",
            "-of",
            "json",
            "-show_streams",
            "-show_format",
            "-i",
        ])
        .arg(path);
    let probe: Probe = serde_json::from_slice(&run(command)?)?;
    let stream = probe
        .streams
        .into_iter()
        .find(|s| s.codec_type.as_deref() == Some("video"))
        .ok_or_else(|| Error::Video("no video stream".into()))?;
    let duration = probe
        .format
        .duration
        .and_then(|s| s.parse::<f64>().ok())
        .filter(|v| v.is_finite() && *v > 0.0)
        .ok_or_else(|| Error::Video("invalid duration".into()))?;
    let frame_rate = stream
        .avg_frame_rate
        .as_deref()
        .and_then(rate)
        .filter(|v| *v > 0.0)
        .or_else(|| {
            stream
                .r_frame_rate
                .as_deref()
                .and_then(rate)
                .filter(|v| *v > 0.0)
        })
        .ok_or_else(|| Error::Video("invalid frame rate".into()))?;
    Ok(VideoMetadata {
        duration,
        width: stream
            .width
            .ok_or_else(|| Error::Video("missing width".into()))?,
        height: stream
            .height
            .ok_or_else(|| Error::Video("missing height".into()))?,
        codec: stream.codec_name.unwrap_or_else(|| "unknown".into()),
        frame_rate,
    })
}

pub fn extract_frame(input: &Path, seconds: f64, output: &Path) -> Result<()> {
    if !seconds.is_finite() || seconds < 0.0 {
        return Err(Error::Invalid(
            "timestamp must be nonnegative and finite".into(),
        ));
    }
    let meta = inspect(input)?;
    if seconds >= meta.duration {
        return Err(Error::Invalid("timestamp is beyond video duration".into()));
    }
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(input)
        .args([
            "-ss",
            &seconds.to_string(),
            "-frames:v",
            "1",
            "-f",
            "image2",
            "-vcodec",
            "mjpeg",
        ])
        .arg(output);
    run(command)?;
    if !output.is_file() || output.metadata()?.len() == 0 {
        return Err(Error::Video("frame extraction produced no image".into()));
    }
    Ok(())
}

pub fn clip(input: &Path, start: f64, end: f64, output: &Path) -> Result<()> {
    if !start.is_finite() || !end.is_finite() || start < 0.0 || end <= start {
        return Err(Error::Invalid("clip requires 0 <= start < end".into()));
    }
    let meta = inspect(input)?;
    if end > meta.duration {
        return Err(Error::Invalid("clip end is beyond video duration".into()));
    }
    let mut command = Command::new("ffmpeg");
    command
        .args(["-hide_banner", "-loglevel", "error", "-nostdin", "-y", "-i"])
        .arg(input)
        .args([
            "-ss",
            &start.to_string(),
            "-t",
            &(end - start).to_string(),
            "-c:v",
            "libx264",
            "-c:a",
            "aac",
        ])
        .arg(output);
    run(command)?;
    if !output.is_file() || output.metadata()?.len() == 0 {
        return Err(Error::Video("clip produced no video".into()));
    }
    Ok(())
}
