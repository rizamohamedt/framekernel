"""Fixed SSDlite object detection worker. Protocol v1: image path and threshold in, JSON out."""
import argparse
import hashlib
import json
import os
import sys
import tempfile
import urllib.request
from pathlib import Path

os.environ["TORCH_FORCE_WEIGHTS_ONLY_LOAD"] = "1"

import torch
from PIL import Image
from torchvision.models.detection import (
    SSDLite320_MobileNet_V3_Large_Weights,
    ssdlite320_mobilenet_v3_large,
)


WEIGHT_SHA256 = "a79551df90c79834bcd3bb3845ef9d966b5449a3a9b2833ae8404778ca5d65d2"
WEIGHT_URL = "https://download.pytorch.org/models/ssdlite320_mobilenet_v3_large_coco-a79551df.pth"
WEIGHT_NAME = "ssdlite320_mobilenet_v3_large_coco-a79551df.pth"


def weight_path() -> Path:
    cache = Path(torch.hub.get_dir()) / "checkpoints"
    cache.mkdir(parents=True, exist_ok=True)
    target = cache / WEIGHT_NAME
    if target.is_file() and hashlib.sha256(target.read_bytes()).hexdigest() == WEIGHT_SHA256:
        return target
    with tempfile.NamedTemporaryFile(dir=cache, delete=False) as output:
        temp = Path(output.name)
        try:
            digest = hashlib.sha256()
            size = 0
            with urllib.request.urlopen(WEIGHT_URL, timeout=30) as response:
                while chunk := response.read(1024 * 1024):
                    size += len(chunk)
                    if size > 50 * 1024 * 1024:
                        raise ValueError("model weights exceed 50 MiB")
                    digest.update(chunk)
                    output.write(chunk)
            if digest.hexdigest() != WEIGHT_SHA256:
                raise ValueError("model weight checksum mismatch")
            output.flush()
            os.fsync(output.fileno())
            temp.replace(target)
        finally:
            temp.unlink(missing_ok=True)
    return target


def main() -> None:
    parser = argparse.ArgumentParser()
    parser.add_argument("image")
    parser.add_argument("--threshold", type=float, default=0.5)
    args = parser.parse_args()
    if not 0 <= args.threshold <= 1:
        parser.error("threshold must be between 0 and 1")
    weights = SSDLite320_MobileNet_V3_Large_Weights.COCO_V1
    model = ssdlite320_mobilenet_v3_large(weights=None, weights_backbone=None)
    state = torch.load(weight_path(), map_location="cpu", weights_only=True)
    model.load_state_dict(state)
    model.eval()
    with Image.open(args.image) as source:
        image = source.convert("RGB")
    tensor = weights.transforms()(image)
    with torch.inference_mode():
        prediction = model([tensor])[0]
    detections = []
    for box, label, score in zip(
        prediction["boxes"].tolist(),
        prediction["labels"].tolist(),
        prediction["scores"].tolist(),
    ):
        if score < args.threshold:
            continue
        detections.append({
            "box": [round(float(v), 3) for v in box],
            "class_id": int(label),
            "label": weights.meta["categories"][label],
            "score": round(float(score), 6),
        })
    json.dump({
        "protocol_version": 1,
        "model": "torchvision/ssdlite320_mobilenet_v3_large/COCO_V1@sha256:" + WEIGHT_SHA256,
        "torch_version": torch.__version__,
        "detections": detections,
    }, sys.stdout)
    sys.stdout.write("\n")


if __name__ == "__main__":
    main()
