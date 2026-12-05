#!/usr/bin/env bash
set -euo pipefail
cd "$(dirname "$0")/.."
uv sync --directory workers/python --locked
cargo build -p framekernel
bin="$PWD/target/debug/framekernel"
python="$PWD/workers/python/.venv/bin/python"
workspace="$(mktemp -d)"
trap 'rm -rf "$workspace"' EXIT
curl -fLsS https://raw.githubusercontent.com/pytorch/vision/main/gallery/assets/dog1.jpg -o "$workspace/dog.jpg"
ffmpeg -hide_banner -loglevel error -loop 1 -i "$workspace/dog.jpg" -t 2 -r 5 -c:v mpeg4 -y "$workspace/dog.mp4"
"$bin" --workspace "$workspace" init
"$bin" --workspace "$workspace" dataset create animals
"$bin" --workspace "$workspace" dataset import animals "$workspace/dog.mp4"
hash="$("$bin" --workspace "$workspace" dataset query animals | python3 -c 'import json,sys; print(json.load(sys.stdin)[0]["hash"])')"
"$bin" --workspace "$workspace" infer animals "$hash" --at 0.5 --threshold 0.3 --python "$python" > "$workspace/result.json"
python3 - "$workspace/result.json" <<'PY'
import json, sys
result = json.load(open(sys.argv[1]))
assert any(d['label'] == 'dog' for d in result['detections']), result
print(json.dumps(result, indent=2))
PY
"$bin" --workspace "$workspace" inference list animals
python3 examples/mcp-detection.py "$workspace" "$hash" "$python"
"$bin" --workspace "$workspace" annotation find animals dog --min-score 0.3
"$bin" --workspace "$workspace" annotation export animals --output "$workspace/annotations.jsonl"
test -s "$workspace/annotations.jsonl"
"$bin" --workspace "$workspace" dataset clip animals "$hash" --start 0.25 --end 1.25 --output "$workspace/dog-segment.mp4"
test -s "$workspace/dog-segment.mp4"
ffmpeg -v error -i "$workspace/dog.mp4" -vf 'tpad=stop_mode=add:stop_duration=1' -c:v mpeg4 "$workspace/track.mp4"
"$bin" --workspace "$workspace" dataset import animals "$workspace/track.mp4"
track_hash="$("$bin" --workspace "$workspace" dataset query animals | python3 -c 'import json,sys; print(next(v["hash"] for v in json.load(sys.stdin) if v["source_name"]=="track.mp4"))')"
python3 examples/mask-track.py "$workspace" "$track_hash" "$python"
