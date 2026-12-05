use framekernel_core::{video, workspace::Workspace};
use std::{path::Path, process::Command};

fn fixture(path: &Path) {
    let status = Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-f",
            "lavfi",
            "-i",
            "testsrc2=size=160x120:rate=10:duration=2",
            "-c:v",
            "mpeg4",
            "-y",
        ])
        .arg(path)
        .status()
        .unwrap();
    assert!(status.success());
}

#[test]
fn imports_deduplicates_and_processes_video() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("sample.mp4");
    fixture(&input);
    let mut ws = Workspace::init(dir.path()).unwrap();
    ws.create_dataset("robotics").unwrap();
    let first = ws.import("robotics", &input).unwrap();
    assert_eq!(first.imported, 1);
    let second = ws.import("robotics", &input).unwrap();
    assert_eq!(second.already_present, 1);
    let videos = ws.videos("robotics", 10).unwrap();
    assert_eq!(videos.len(), 1);
    assert_eq!(videos[0].width, 160);
    assert_eq!(videos[0].height, 120);
    assert_eq!(videos[0].codec, "mpeg4");
    assert!(videos[0].duration >= 1.9);
    assert_eq!(ws.dataset("robotics").unwrap().version, 1);
    let report = ws.verify_dataset("robotics").unwrap();
    assert_eq!(report.checked, 1);
    assert!(report.missing.is_empty() && report.mismatched.is_empty());
    let export = dir.path().join("export.jsonl");
    assert_eq!(ws.export_jsonl("robotics", &export).unwrap(), 1);
    assert!(
        std::fs::read_to_string(export)
            .unwrap()
            .contains(&videos[0].hash)
    );
    let stored = ws.video_path("robotics", &videos[0].hash).unwrap();
    std::fs::remove_file(input).unwrap();
    let frame = dir.path().join("frame.jpg");
    video::extract_frame(&stored, 0.5, &frame).unwrap();
    assert!(frame.metadata().unwrap().len() > 100);
    let clip = dir.path().join("clip.mp4");
    video::clip(&stored, 0.25, 1.25, &clip).unwrap();
    let clipped = video::inspect(&clip).unwrap();
    assert!(clipped.duration > 0.8 && clipped.duration < 1.3);
}

#[test]
fn rejects_invalid_media_and_paths() {
    let dir = tempfile::tempdir().unwrap();
    let mut ws = Workspace::init(dir.path()).unwrap();
    assert!(ws.create_dataset("../escape").is_err());
    ws.create_dataset("safe").unwrap();
    let bad = dir.path().join("bad.mp4");
    std::fs::write(&bad, b"not a video").unwrap();
    let report = ws.import("safe", &bad).unwrap();
    assert_eq!(report.imported, 0);
    assert_eq!(report.rejected.len(), 1);
    assert!(ws.videos("safe", 10).unwrap().is_empty());
    assert!(ws.object_path("../escape").is_err());
    assert!(ws.video_path("safe", &"a".repeat(64)).is_err());
}

#[test]
fn validates_timestamp_bounds() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("sample.mp4");
    fixture(&input);
    let frame = dir.path().join("frame.jpg");
    assert!(video::extract_frame(&input, -1.0, &frame).is_err());
    assert!(video::extract_frame(&input, f64::NAN, &frame).is_err());
    assert!(video::extract_frame(&input, 2.0, &frame).is_err());
    assert!(video::clip(&input, 1.0, 0.5, &dir.path().join("bad.mp4")).is_err());
}

#[test]
fn directory_import_persists_and_detects_corruption() {
    let dir = tempfile::tempdir().unwrap();
    let videos = dir.path().join("videos");
    std::fs::create_dir(&videos).unwrap();
    fixture(&videos.join("first.mp4"));
    std::fs::write(videos.join("broken.mp4"), b"broken").unwrap();
    let mut ws = Workspace::init(dir.path()).unwrap();
    ws.create_dataset("collection").unwrap();
    let report = ws.import("collection", &videos).unwrap();
    assert_eq!(report.scanned, 2);
    assert_eq!(report.imported, 1);
    assert_eq!(report.rejected.len(), 1);
    let hash = ws.videos("collection", 10).unwrap()[0].hash.clone();
    drop(ws);
    let mut ws = Workspace::open(dir.path()).unwrap();
    assert_eq!(ws.dataset("collection").unwrap().video_count, 1);
    std::fs::write(ws.object_path(&hash).unwrap(), b"tampered").unwrap();
    let reimport = ws.import("collection", &videos.join("first.mp4"));
    assert!(reimport.unwrap().rejected[0].contains("corrupt"));
    let result = ws.verify_dataset("collection").unwrap();
    assert_eq!(result.mismatched, vec![hash]);
}

#[test]
fn frame_artifacts_are_persistent_and_scoped_to_workspace() {
    let dir = tempfile::tempdir().unwrap();
    let input = dir.path().join("sample.mp4");
    fixture(&input);
    let mut ws = Workspace::init(dir.path()).unwrap();
    ws.create_dataset("demo").unwrap();
    ws.import("demo", &input).unwrap();
    let hash = ws.videos("demo", 10).unwrap()[0].hash.clone();
    let artifact = ws.extract_frame_artifact("demo", &hash, 0.5).unwrap();
    assert!(artifact.path.is_file());
    assert_eq!(
        artifact.path.parent().unwrap(),
        ws.root().join(".framekernel/artifacts")
    );
    assert!(ws.extract_frame_artifact("demo", &hash, 3.0).is_err());
    let clip = ws.clip_artifact("demo", &hash, 0.25, 1.25).unwrap();
    assert_eq!(clip.end_timestamp, Some(1.25));
    assert!(clip.path.is_file());
    drop(ws);
    let ws = Workspace::open(dir.path()).unwrap();
    let stored = ws.artifact(artifact.id).unwrap();
    assert_eq!(stored.bytes, artifact.bytes);
    assert_eq!(ws.artifacts(10).unwrap().len(), 2);
    assert_eq!(ws.artifact(clip.id).unwrap().end_timestamp, Some(1.25));
    assert!(ws.artifact(clip.id + 1).is_err());
}
