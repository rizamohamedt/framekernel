#!/usr/bin/env bash
set -eu
cd "$(dirname "$0")/.."
uv sync --directory workers/python --locked
cargo build --locked -p framekernel
tmp="$(mktemp -d)"
trap 'rm -rf "$tmp"' EXIT
fk() { target/debug/framekernel --workspace "$tmp" "$@"; }
mkdir "$tmp/videos"
curl -fsSL https://raw.githubusercontent.com/pytorch/vision/main/gallery/assets/dog1.jpg -o "$tmp/input.jpg"
for size in 400 480; do
 ffmpeg -loglevel error -loop 1 -i "$tmp/input.jpg" -vf "scale=$size:$size" -r 4 -t 2 -c:v mpeg4 "$tmp/videos/$size.mp4"
done
fk init
fk dataset create animals
fk dataset import animals "$tmp/videos"
fk batch estimate animals --interval 1 --price-per-sample 0.25 > "$tmp/estimate"
fk batch run animals --python workers/python/.venv/bin/python --interval 1 > "$tmp/status"
fk batch results 1 > "$tmp/tracks"
python3 - "$tmp" <<'PY'
from pathlib import Path
import json, sys
root = Path(sys.argv[1])
status = json.loads((root/'status').read_text())
assert (status['state'],status['videos'],status['frames']) == ('complete',2,4), status
estimate = json.loads((root/'estimate').read_text())
assert estimate['samples'] == status['frames'] and estimate['estimated_cost'] == 1
rows = json.loads((root/'tracks').read_text())
assert len({row['hash'] for row in rows}) == 2
for video in {row['hash'] for row in rows}:
    samples = [row for row in rows if row['hash']==video]
    assert [row['timestamp'] for row in samples] == [0,1]
    ids = [[o['track_id'] for o in row['objects'] if o['detection']['label']=='dog'] for row in samples]
    assert len(ids[0])==1 and ids[0]==ids[1], ids
print('two videos, four samples, stable dog tracks')
PY
