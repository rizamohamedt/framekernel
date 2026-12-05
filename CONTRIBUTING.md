# Contributing

Open an issue describing the change before undertaking a large feature. Keep PRs focused and include tests for behavior changes.

Run `cargo fmt --all --check`, `cargo clippy --workspace --all-targets -- -D warnings`, and `cargo test --workspace` before submitting. Video tests require FFmpeg and ffprobe on `PATH`.

Do not commit datasets, model weights, credentials, or generated workspace state.
