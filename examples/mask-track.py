"""Exercise seeded tracking and loss on a dog clip followed by a blank frame."""
import json
import subprocess
import sys
import zipfile
from pathlib import Path

workspace, video, python = sys.argv[1:]
root = Path(__file__).resolve().parents[1]
binary = root / "target/debug/framekernel"


def track(x, y):
    return subprocess.run([binary, "--workspace", workspace, "track-mask", "animals", video,
                           "--start", "0", "--end", "3", "--interval", "1", "--x", str(x),
                           "--y", str(y), "--python", python], capture_output=True, text=True)


result = track(0.5, 0.5)
assert result.returncode == 0, result.stderr
with zipfile.ZipFile(json.loads(result.stdout)["path"]) as archive:
    manifest = json.loads(archive.read("manifest.json"))
    assert manifest["label"] == "dog", manifest
    assert [s["status"] for s in manifest["samples"]] == ["tracked", "tracked", "lost"], manifest
    for sample in manifest["samples"][:2]:
        assert archive.read(sample["path"]).startswith(b"\x89PNG")
missing = track(0, 0)
assert missing.returncode and "no detected instance" in missing.stderr, missing
