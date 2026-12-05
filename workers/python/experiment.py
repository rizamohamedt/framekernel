"""Fit and evaluate a linear classifier on frozen SSDlite backbone features."""
import argparse
import hashlib
import json
import math
import os
import sqlite3
import subprocess
import tempfile
from pathlib import Path

import torch
import torchvision
from PIL import Image
from torchvision.models.detection import ssdlite320_mobilenet_v3_large

from infer import WEIGHT_SHA256, WEIGHT_URL
from weights import checked_weights


def samples(db, dataset):
    rows = db.execute("SELECT hash,label,start,end FROM sections WHERE dataset=? AND NOT EXISTS (SELECT 1 FROM section_predictions WHERE section=sections.id) ORDER BY hash,start,end,id", (dataset,))
    result = [dict(hash=h, label=l, start=s, end=e) for h, l, s, e in rows.fetchmany(513)]
    if not 1 <= len(result) <= 512:
        raise ValueError("expected 1–512 labeled sections per split")
    return result


def backbone():
    net = ssdlite320_mobilenet_v3_large(weights=None, weights_backbone=None)
    net.load_state_dict(torch.load(checked_weights(WEIGHT_URL, WEIGHT_SHA256, 50 << 20),
                                   weights_only=True, map_location="cpu"))
    return net.eval()


@torch.no_grad()
def features(net, state, rows):
    vectors = []
    with tempfile.TemporaryDirectory() as temp:
        frame = Path(temp) / "sample.png"
        for row in rows:
            digest = row["hash"]
            if len(digest) != 64 or any(c not in "0123456789abcdef" for c in digest):
                raise ValueError("invalid video hash")
            path = state / "objects" / digest[:2] / digest
            mid = (row["start"] + row["end"]) / 2
            subprocess.run(["ffmpeg", "-nostdin", "-v", "error", "-y", "-protocol_whitelist", "file",
                            "-ss", str(mid), "-i", str(path), "-frames:v", "1", "-vf", "scale=320:320",
                            str(frame)], check=True, timeout=60)
            with Image.open(frame) as im:
                tensor = torchvision.transforms.functional.to_tensor(im.convert("RGB"))
            frame.unlink()
            images, _ = net.transform([tensor], None)
            maps = net.backbone(images.tensors)
            vectors.append(torch.cat([v.mean(dim=(2, 3)) for v in maps.values()], dim=1)[0])
    return torch.nn.functional.normalize(torch.stack(vectors))


def train(state, args):
    torch.manual_seed(args.seed)
    torch.use_deterministic_algorithms(True)
    with sqlite3.connect((state / "metadata.db").as_uri()+"?mode=ro", uri=True) as db:
        db.execute("BEGIN")
        training, validation = [samples(db, d) for d in (args.training, args.validation)]
    if {r["hash"] for r in training} & {r["hash"] for r in validation}:
        raise ValueError("train and validation splits share source videos")
    labels = sorted({r["label"] for r in training})
    if len(labels) < 2 or set(labels) != {r["label"] for r in validation}:
        raise ValueError("both splits must contain the same two or more labels")
    net = backbone()
    x, v = features(net, state, training), features(net, state, validation)
    y, expected = [torch.tensor([labels.index(r["label"]) for r in rows]) for rows in (training, validation)]
    head = torch.nn.Linear(x.shape[1], len(labels))
    optimizer = torch.optim.Adam(head.parameters(), lr=0.02)
    for _ in range(args.epochs):
        loss = torch.nn.functional.cross_entropy(head(x), y)
        optimizer.zero_grad()
        loss.backward()
        optimizer.step()
    with torch.no_grad():
        predicted = head(v).argmax(1)
    confusion = torch.bincount(expected * len(labels) + predicted, minlength=len(labels)**2).reshape(len(labels), len(labels))
    f1 = 2 * confusion.diag() / (confusion.sum(0) + confusion.sum(1)).clamp(min=1)
    signature = hashlib.sha256(json.dumps([labels, validation],sort_keys=True).encode()).hexdigest()
    report = dict(protocol=1, backbone_sha256=WEIGHT_SHA256, torch=torch.__version__, torchvision=torchvision.__version__,
                  seed=args.seed, epochs=args.epochs, learning_rate=0.02, labels=labels, training=training,
                  validation=validation, evaluation_signature=signature, accuracy=(expected==predicted).float().mean().item(),
                  macro_f1=f1.mean().item(), confusion=confusion.tolist())
    parent = state / "experiments"
    parent.mkdir(exist_ok=True)
    with tempfile.TemporaryDirectory(dir=parent) as staging:
        path = Path(staging)
        (path/"report.json").write_text(json.dumps(report))
        (path/"head.json").write_text(json.dumps(dict(weight=head.weight.tolist(),bias=head.bias.tolist())))
        # Publish both files together only after training and evaluation finish.
        import uuid
        target = parent / uuid.uuid4().hex
        os.rename(path, target)
    return dict(experiment=target.name, accuracy=report["accuracy"], macro_f1=report["macro_f1"])


def read_run(state, key):
    if len(key)!=32 or any(c not in "0123456789abcdef" for c in key):
        raise ValueError("invalid experiment id")
    return state/"experiments"/key


def segment(state, args):
    if not 0.1 <= args.interval <= 3600 or not 0 <= args.threshold <= 1:
        raise ValueError("interval must be 0.1–3600 seconds and threshold 0–1")
    model_dir = read_run(state, args.experiment)
    report = json.loads((model_dir / "report.json").read_text())
    head = json.loads((model_dir / "head.json").read_text())
    weights, bias = torch.tensor(head["weight"]), torch.tensor(head["bias"])
    with sqlite3.connect((state / "metadata.db").as_uri()+"?mode=rw", uri=True) as db:
        video = db.execute("SELECT v.duration FROM videos v JOIN dataset_videos m ON m.video_hash=v.hash "
                           "JOIN datasets d ON d.id=m.dataset_id WHERE d.name=? AND v.hash=?",
                           (args.dataset,args.hash)).fetchone()
        if not video:
            raise ValueError("video missing from dataset")
        duration = video[0]
        windows = math.ceil(duration/args.interval)
        if windows > 4096:
            raise ValueError("more than 4096 samples requested; increase interval")
        net = backbone()
        sections = []
        for index in range(windows):
            start = index * args.interval
            end = min((index+1) * args.interval, duration)
            x = features(net,state,[dict(hash=args.hash,start=start,end=end)])
            scores = torch.nn.functional.linear(x,weights,bias).softmax(1)[0]
            score = float(scores.max())
            if score < args.threshold:
                continue
            label = report["labels"][int(scores.argmax())]
            if sections and sections[-1]["label"] == label and sections[-1]["end"] == start:
                sections[-1]["end"] = end
            else:
                sections.append(dict(label=label,start=start,end=end))
        for section in sections:
            cur = db.execute("INSERT INTO sections(dataset,hash,label,start,end) VALUES(?,?,?,?,?)",
                             (args.dataset,args.hash,section["label"],section["start"],section["end"]))
            db.execute("INSERT INTO section_predictions(section,experiment,interval,threshold) VALUES(?,?,?,?)",
                       (cur.lastrowid,args.experiment,args.interval,args.threshold))
            section["id"] = cur.lastrowid
        return dict(experiment=args.experiment, windows=windows, sections=sections)


def main():
    parser=argparse.ArgumentParser()
    parser.add_argument("--workspace", required=True, type=Path)
    sub=parser.add_subparsers(dest="command", required=True)
    fit=sub.add_parser("train")
    fit.add_argument("training")
    fit.add_argument("validation")
    fit.add_argument("--epochs", type=int, default=30, choices=range(1,501), metavar="1..500")
    fit.add_argument("--seed", type=int, default=42)
    compare=sub.add_parser("compare")
    compare.add_argument("left")
    compare.add_argument("right")
    predict=sub.add_parser("predict")
    predict.add_argument("experiment")
    predict.add_argument("hash")
    predict.add_argument("at",type=float)
    timeline=sub.add_parser("segment")
    timeline.add_argument("experiment")
    timeline.add_argument("dataset")
    timeline.add_argument("hash")
    timeline.add_argument("--interval",type=float,default=1.)
    timeline.add_argument("--threshold",type=float,default=0.5)
    args=parser.parse_args()
    state=args.workspace.resolve()/".framekernel"
    if args.command=="train":
        result=train(state,args)
    elif args.command=="segment":
        result=segment(state,args)
    elif args.command=="compare":
        a,b=[json.loads((read_run(state,key)/"report.json").read_text()) for key in (args.left,args.right)]
        if a["evaluation_signature"]!=b["evaluation_signature"]:
            raise ValueError("validation sets or labels differ")
        result={m:{"left":a[m],"right":b[m],"delta":b[m]-a[m]} for m in ("accuracy","macro_f1")}
    else:
        path=read_run(state,args.experiment)
        report=json.loads((path/"report.json").read_text())
        head=json.loads((path/"head.json").read_text())
        x=features(backbone(),state,[dict(hash=args.hash,start=args.at,end=args.at)])
        scores=torch.nn.functional.linear(x,torch.tensor(head["weight"]),torch.tensor(head["bias"])).softmax(1)[0]
        result=dict(label=report["labels"][int(scores.argmax())],score=float(scores.max()),timestamp=args.at)
    print(json.dumps(result))


if __name__=="__main__":
    main()
