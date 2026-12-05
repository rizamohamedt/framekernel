"""Report the JPEG signature and content hash of the sampled frame."""
import hashlib
import json
import sys
from pathlib import Path

frame = Path(sys.argv[1]).read_bytes()
print(json.dumps({"jpeg": frame.startswith(b"\xff\xd8"), "sha256": hashlib.sha256(frame).hexdigest()}))
