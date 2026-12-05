import hashlib
import os
import tempfile
import urllib.request
from pathlib import Path

import torch


def checked_weights(url: str, expected: str, max_bytes: int) -> Path:
    cache = Path(torch.hub.get_dir()) / "checkpoints"
    cache.mkdir(parents=True, exist_ok=True)
    target = cache / url.rsplit("/", 1)[1]
    if target.is_file() and target.stat().st_size <= max_bytes:
        with target.open("rb") as cached:
            if hashlib.file_digest(cached, "sha256").hexdigest() == expected:
                return target
    with tempfile.NamedTemporaryFile(dir=cache, delete=False) as output:
        temp = Path(output.name)
        try:
            digest = hashlib.sha256()
            size = 0
            with urllib.request.urlopen(url, timeout=30) as response:
                while chunk := response.read(1024 * 1024):
                    size += len(chunk)
                    if size > max_bytes:
                        raise ValueError("model weights exceed the model size limit")
                    digest.update(chunk)
                    output.write(chunk)
            if digest.hexdigest() != expected:
                raise ValueError("model weight checksum mismatch")
            output.flush()
            os.fsync(output.fileno())
            temp.replace(target)
        finally:
            temp.unlink(missing_ok=True)
    return target
