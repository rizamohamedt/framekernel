#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
cargo build -p framekernel
bin="$PWD/target/debug/framekernel"
workspace="$(mktemp -d)"
trap 'rm -rf "$workspace"' EXIT
mkdir "$workspace/videos"
ffmpeg -hide_banner -loglevel error -f lavfi -i 'testsrc2=size=160x120:rate=10:duration=2' -c:v mpeg4 -y "$workspace/videos/sample.mp4"
"$bin" --workspace "$workspace" init
"$bin" --workspace "$workspace" dataset create demo
"$bin" --workspace "$workspace" dataset import demo "$workspace/videos"
"$bin" --workspace "$workspace" dataset inspect demo
"$bin" --workspace "$workspace" dataset query demo
hash="$("$bin" --workspace "$workspace" dataset query demo | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["hash"])')"
"$bin" --workspace "$workspace" dataset frames demo "$hash" --at 0.5 --output "$workspace/frame.jpg"
"$bin" --workspace "$workspace" dataset clip demo "$hash" --start 0.25 --end 1.25 --output "$workspace/clip.mp4"
"$bin" --workspace "$workspace" dataset verify demo
"$bin" --workspace "$workspace" dataset export demo --output "$workspace/export.jsonl"
test -s "$workspace/frame.jpg"
test -s "$workspace/clip.mp4"
test -s "$workspace/export.jsonl"
echo 'local demo passed'
