# framekernel

Give your agents eyes.

Framekernel is a local Rust runtime for ingesting video datasets, inspecting media, and extracting frames and clips. This repository is an early functional milestone. Model inference, jobs, MCP, training, remote storage, HTTP APIs, and a web dashboard are not implemented yet.

## Requirements

- Rust 1.98 or newer
- FFmpeg and ffprobe on `PATH`
- macOS or Linux

## Build

```sh
cargo build --release -p framekernel
```

The binary is `target/release/framekernel`.

## Quickstart

```sh
mkdir my-workspace
framekernel --workspace my-workspace init
framekernel --workspace my-workspace dataset create robotics
framekernel --workspace my-workspace dataset import robotics ./videos
framekernel --workspace my-workspace dataset inspect robotics
framekernel --workspace my-workspace dataset query robotics
```

The query returns video hashes and metadata as JSON. Use a returned hash to extract media:

```sh
framekernel --workspace my-workspace dataset frames robotics HASH --at 1.5 --output frame.jpg
framekernel --workspace my-workspace dataset clip robotics HASH --start 1 --end 3 --output clip.mp4
framekernel --workspace my-workspace dataset verify robotics
framekernel --workspace my-workspace dataset export robotics --output records.jsonl
```

`framekernel video inspect PATH` can inspect a video without a workspace. `framekernel doctor` checks FFmpeg availability. `framekernel --help` lists all commands.

Run `examples/local-demo.sh` for a reproducible two-second synthetic video workflow. It builds the CLI, creates a temporary workspace, imports the video, queries it, extracts a frame and clip, verifies the stored bytes, and exports metadata.

## Architecture

`framekernel-core` owns workspace state, SQLite metadata, content addressed video storage, and FFmpeg subprocess integration. `framekernel` is a thin CLI over the same library. Imports hash files in 1 MiB chunks and copy them into `.framekernel/objects`. The SQLite database tracks datasets, video metadata, membership, and a version counter incremented for each new video. Reimporting the same bytes into a dataset does not create another record.

Each video operation passes arguments directly to FFmpeg or ffprobe, without a shell. Frame extraction decodes to a JPEG at the requested timestamp; clipping re-encodes the selected interval. FFmpeg's input format and codec support determine which files can be processed.

## Current limits

- Local files only. S3, Hugging Face, Parquet, SQL query tooling, and multi-camera metadata are pending.
- Import is sequential and rejects malformed videos individually. It does not yet have cancellation, quotas, or a timeout for FFmpeg.
- Dataset JSON queries are limited to 1,000 records per call. JSONL export streams all records.
- Stored bytes can be verified with `dataset verify`. The import path does not yet handle concurrent writers for the same content hash.
- There is no model inference or agent protocol server in this milestone.

## Security

The CLI operates with the invoking user's filesystem permissions. It does not expose a network port. See [SECURITY.md](SECURITY.md) for the current trust boundary and limits.

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
examples/local-demo.sh
```

Tests generate small videos with FFmpeg. See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidance.

## License

Apache License 2.0. See [LICENSE](LICENSE).
