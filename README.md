# Framekernel

[Framekernel project homepage](https://rizamohamedt.github.io/framekernel/) · Local video analysis and object tracking in Rust.

Framekernel is a local Rust runtime for video datasets. Import recordings, track objects across samples, label time intervals, train a frame classifier, and export clips or a portable dataset. The CLI and stdio MCP server share a SQLite workspace.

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

## Object detection

The optional Python worker runs TorchVision SSDlite320 MobileNetV3 Large with COCO V1 weights. The model detects COCO object classes and returns bounding boxes, class labels, scores, and frame timestamps. Inference runs persist in SQLite. The model file is downloaded on first use, verified against a pinned SHA-256 checksum, and never committed to this repository. This fixed worker executes on CPU; it is not an isolation boundary.

```sh
uv sync --directory workers/python --locked
framekernel --workspace my-workspace infer robotics HASH --at 1.5 --threshold 0.3 --python workers/python/.venv/bin/python
framekernel --workspace my-workspace inference list robotics
framekernel --workspace my-workspace inference get 1
framekernel --workspace my-workspace annotation find robotics dog --min-score 0.3
framekernel --workspace my-workspace annotation export robotics --output annotations.jsonl
framekernel --workspace my-workspace artifact list
framekernel --workspace my-workspace artifact get 1
```

Run `examples/detection-demo.sh` to download a [TorchVision dog image](https://github.com/pytorch/vision/blob/main/gallery/assets/dog1.jpg), create a short video, detect the dog through the CLI and MCP, and verify that the result persists. The image and model weights are used only during the demo and are not redistributed in this repository. TorchVision code is [BSD-3-Clause licensed](https://github.com/pytorch/vision/blob/main/LICENSE).

## Batch analysis and tracking

`framekernel batch run animals --interval 1 --python workers/python/.venv/bin/python` samples each video in a snapshot of the dataset at one-second intervals. It writes the batch ID to stderr. Use `framekernel batch status ID` for progress and `framekernel batch results ID --limit 20` for detections. Pass the last result’s run number as `--after` for the next page.

Run `batch estimate DATASET --interval 1` to count samples before inference. Add `--price-per-sample RATE` to estimate cost at a supplied unit price.

The MCP tool `analyze_batch` returns an ID immediately. Use `batch_status` and `batch_results` while the server runs. Each video starts a new set of track IDs. The tracker matches detections of the same class by box overlap between consecutive samples. A missed detection ends a track. Fast motion, crossings, and long sampling intervals can change an object's ID. Timestamps are requested sample times. Closing the worker can leave a batch marked running.

Run `examples/test-batch.sh` to check two videos with the real detector.

## Masks, labels and experiments

The optional TorchVision Mask R-CNN worker exports binary instance masks as PNGs inside a ZIP archive. To follow one instance, select a point inside it at the starting timestamp. Coordinates run from 0 to 1 relative to the displayed image, with the origin at the top left. The tracker matches same-class masks with at least 20% intersection over union and records the first lost sample. Each request supports up to 64 samples.

```sh
framekernel masks animals HASH --at 0 --python workers/python/.venv/bin/python
framekernel track-mask animals HASH --start 0 --end 2 --interval 0.5 --x 0.5 --y 0.5 --python workers/python/.venv/bin/python
framekernel curate tag animals HASH reviewed
framekernel curate section animals HASH walking 0 1.5
framekernel curate timeline animals HASH
framekernel curate clip SECTION_ID
```

Label two datasets with the same classes and different videos, then train and evaluate a linear classifier on frozen visual features. Training uses the midpoint of each manually created section. Each run saves its labels, data splits, seed, weights and validation metrics. Apply a saved classifier to generate a timeline or predict a label at a timestamp. The sampling interval determines the resolution of generated boundaries.

```sh
framekernel experiment --python workers/python/.venv/bin/python train training validation
framekernel experiment --python workers/python/.venv/bin/python compare FIRST_RUN SECOND_RUN
framekernel experiment --python workers/python/.venv/bin/python segment RUN animals HASH --interval 0.5
```

## Sources and exports

Search public dataset repositories using `dataset search-hub QUERY --limit 10`. Import a public Hugging Face dataset video by repository, full commit hash and file path using `dataset import-hub` (requires curl). For a configured rclone account, use `dataset import-remote DATASET REMOTE PREFIX`. Both commands stage media locally before import.

```sh
framekernel sql 'select hash, duration from videos order by duration desc limit 10'
framekernel dataset snapshot animals animals.tar --tag reviewed
```

Extract the tar into an empty directory and open the included HTML page to review its media and annotations offline.

## Custom frame recipes

Run `framekernel recipe DATASET HASH examples/frame-recipe.py --at 0` with a local Docker daemon. A Python 3.12 standard-library script receives a JPEG path in its first argument and writes one JSON value (up to 64 KiB) to stdout. The pinned container gets a read-only directory containing the script and frame, one CPU, 256 MiB of memory and 25 seconds of execution time. Network access is disabled inside the container. Docker needs access to pull the base image on first use.

## MCP

`framekernel --workspace PATH mcp serve` starts a stdio MCP server. It offers working dataset listing, inspection, metadata querying, frame and segment artifacts, annotation search, inference run listing, and single-frame object detection. The server also supports tags, time intervals, read-only SQL, batch detection and single-frame masks. Pass `--python PATH` to enable model inference. Frame and segment tools write only into the workspace artifact directory.

After building, register it using absolute paths:

```sh
codex mcp add framekernel -- /absolute/path/to/framekernel --workspace /absolute/path/to/workspace mcp serve --python /absolute/path/to/workers/python/.venv/bin/python
claude mcp add -s local framekernel -- /absolute/path/to/framekernel --workspace /absolute/path/to/workspace mcp serve --python /absolute/path/to/workers/python/.venv/bin/python
```

The workspace must already be initialized. `python3 examples/mcp-smoke.py` exercises stdio negotiation, tool discovery, dataset querying, frame extraction, and clipping. `examples/detection-demo.sh` also invokes detection and retrieval through MCP.

## Architecture

`framekernel-core` owns workspace state, SQLite metadata, content addressed video storage, frame and segment artifacts, structured annotations, and FFmpeg subprocess integration. `framekernel` is a thin CLI over the same library. Imports hash files in 64 KiB chunks and copy them into `.framekernel/objects`. The SQLite database tracks datasets, video metadata, membership, and a version counter incremented for each new video. Reimporting the same bytes into a dataset does not create another record.

Each video operation passes arguments directly to FFmpeg or ffprobe, without a shell. Frame extraction decodes to a JPEG at the requested timestamp; clipping re-encodes the selected interval. FFmpeg's input format and codec support determine which files can be processed.

## Current limits

- Remote imports copy media into local storage. Parquet ingestion and synchronized multi-camera datasets are pending.
- Import is sequential and rejects malformed videos individually. FFmpeg and ffprobe calls have a 60 second wall time limit; inference worker calls have a 180 second limit. There is no cancellation or memory quota.
- Dataset JSON queries are limited to 1,000 records per call. JSONL export streams all records.
- Stored bytes can be verified with `dataset verify`. Imports use an atomic content addressed write and reject an existing object whose bytes fail its hash check. The runtime does not yet coordinate concurrent dataset writers.
- Object detection processes one sampled frame per call. Model load happens for each call. The fixed Python worker runs on the host. Batch analysis runs these calls sequentially. Batch restart recovery is pending. Docker isolation applies only to custom frame recipes.
- MCP is stdio only; no remote server or authentication is provided.

## Security

The CLI operates with the invoking user's filesystem permissions. It does not expose a network port. See [SECURITY.md](SECURITY.md) for the current trust boundary and limits.

## Development

```sh
cargo fmt --all --check
cargo clippy --workspace --all-targets -- -D warnings
cargo test --workspace
examples/local-demo.sh
python3 examples/mcp-smoke.py
examples/detection-demo.sh
examples/test-batch.sh
python3 examples/train-demo.py
```

Tests generate small videos with FFmpeg. See [CONTRIBUTING.md](CONTRIBUTING.md) for contribution guidance.

## License

Apache License 2.0. See [LICENSE](LICENSE).
