"""Track a point-selected instance across sampled frames using mask overlap."""
import argparse
import io
import json
import math
import zipfile
from pathlib import Path

import torch
from PIL import Image
from masks import load_model


def track(args):
    model, weights = load_model(args.threshold)
    previous = label = None
    samples = []
    with zipfile.ZipFile(args.output, "w") as archive, torch.inference_mode():
        for index, path in enumerate(sorted(Path(args.frames).glob("*.jpg"))):
            with Image.open(path) as source:
                source.thumbnail((1280, 1280))
                tensor = weights.transforms()(source.convert("RGB"))
            prediction = model([tensor])[0]
            best = None
            rank = 0
            for i, (category, mask) in enumerate(zip(prediction["labels"], prediction["masks"])):
                pixels = mask[0] >= 0.5
                h, w = pixels.shape
                if previous is None:
                    if not pixels[min(h-1, math.floor(args.y*h)), min(w-1, math.floor(args.x*w))]:
                        continue
                    score = float(prediction["scores"][i])
                else:
                    if int(category) != label:
                        continue
                    score = (pixels & previous).sum().item() / max(1, (pixels | previous).sum().item())
                    if score < 0.2:
                        continue
                if score > rank:
                    rank, best = score, (int(category), pixels)
            at = args.start + index * args.interval
            if best is None:
                if previous is None:
                    raise ValueError("no detected instance contains the seed point")
                samples.append(dict(at=at, status="lost"))
                break
            label, previous = best
            png = io.BytesIO()
            Image.fromarray(previous.byte().mul(255).numpy()).save(png, format="PNG")
            name = f"mask-{index}.png"
            archive.writestr(name, png.getvalue())
            samples.append(dict(at=at, status="tracked", path=name))
        archive.writestr("manifest.json", json.dumps(dict(label=weights.meta["categories"][label],
                         seed=[args.x, args.y], threshold=args.threshold, samples=samples)))


if __name__ == "__main__":
    parser = argparse.ArgumentParser(description=__doc__)
    for name in ("frames", "output"):
        parser.add_argument(name)
    for name in ("start", "interval", "x", "y", "threshold"):
        parser.add_argument(name, type=float)
    track(parser.parse_args())
