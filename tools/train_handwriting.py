"""Build the shared raster classifier. Input files and credits in assets/SOURCES.md.

Only public examples are read here. No access to the user's profile is needed.
"""
from collections import defaultdict
from pathlib import Path
import csv
import gzip
import io
import json
import random
import re
import struct
import sys
import tarfile
import time

import numpy as np
from PIL import Image, ImageDraw
import torch
from torch import nn
from torch.nn import functional as F

ROOT = Path(__file__).resolve().parents[1]
DATA = ROOT / "target/ink-training"
OUT = ROOT / "assets/ink-model.bin"


def modern():
    paths = json.loads(gzip.decompress((ROOT / "assets/handwriting.json.gz").read_bytes()))
    examples = defaultdict(list)
    for ch, ink in paths.items():
        encoded = ch.encode("shift_jis", errors="ignore")
        if "ぁ" <= ch <= "ヾ" or b"\x88\x9f" <= encoded <= b"\x98\x72":
            examples[ch].append(ink)
    lines = (DATA / "all.tdic").read_text(encoding="utf8").splitlines()
    for i, line in enumerate(lines):
        if not line.startswith(":") or lines[i-1] not in examples:
            continue
        strokes = []
        for stroke in lines[i+1:i+1+int(line[1:])]:
            coords = re.findall(r"\((\d+) (\d+)\)", stroke)
            if coords:
                strokes.append([(int(x), int(y)) for x, y in coords])
        if strokes:
            examples[lines[i-1]].append(strokes)
    return examples


def render(strokes, variant):
    # Large working canvas for antialiasing. Vary stroke placement, curvature,
    # sampling density, order and how often the writer keeps the pen down.
    points = [p for line in strokes for p in line]
    x, y = zip(*points)
    cx, cy = (min(x)+max(x))/2, (min(y)+max(y))/2
    w, h = max(x)-min(x), max(y)-min(y)
    side = max(w, h, 1)
    sx, sy = (74/(0.55*side + 0.45*v) for v in (w, h))
    lines = list(strokes)
    if variant % 4 == 0:
        random.shuffle(lines)
    canvas = Image.new("L", (96, 96))
    pen = ImageDraw.Draw(canvas)
    width = random.choice([4, 5, 6, 7])
    last = None
    for line in lines:
        dx, dy = random.gauss(0, 1.6), random.gauss(0, 1.6)
        path = [(round(48 + (x-cx)*sx + dx + random.gauss(0, .65)),
                 round(48 + (y-cy)*sy + dy + random.gauss(0, .65))) for x, y in line]
        if variant % 3 == 1 and len(path) > 4:
            path = path[:-1:2] + path[-1:]
        if last and random.random() < (variant % 5) * .14:
            pen.line([last, path[0]], fill=255, width=width-1)
        pen.line(path, fill=255, width=width, joint="curve")
        last = path[-1]
    return np.array(canvas.resize((24, 24), Image.Resampling.BOX))


def historical():
    examples = defaultdict(list)
    with tarfile.open(DATA / "kkanji.tar", mode="r|") as archive:
        for member in archive:
            if member.isfile() and member.name.endswith(".png"):
                ch = chr(int(member.name.split("/")[-2][2:], 16))
                with Image.open(io.BytesIO(archive.extractfile(member).read())) as im:
                    examples[ch].append(np.array(im.convert("L").resize((20, 20))))
    with (DATA / "k49_classmap.csv").open(encoding="utf-8-sig") as f:
        labels = [row[-1] for row in list(csv.reader(f))[1:]]
    y = np.load(DATA / "k49-train-labels.npz")["arr_0"]
    x = np.load(DATA / "k49-train-imgs.npz")["arr_0"]
    for i, ch in enumerate(labels):
        indices = np.flatnonzero(y == i).tolist()
        for j in random.sample(indices, min(400, len(indices))):
            examples[ch].append(np.array(Image.fromarray(x[j]).resize((20, 20))))
    return examples


def dataset():
    regular = modern()
    cursive = {ch: values for ch, values in historical().items() if len(values) >= 25}
    chars = sorted(regular.keys() | cursive.keys())
    train, held_out, simulated = [], [], []
    for i, ch in enumerate(chars):
        if ch in cursive:
            values = cursive[ch]
            random.shuffle(values)
            n = min(25, len(values) // 8)
            for j, image in enumerate(values[:n+220]):
                (held_out if j < n else train).append((np.pad(image, 2), i))
        if ch in regular:
            sources = regular[ch]
            for j in range(20):
                sample = render(sources[j % len(sources)], j)
                (train if j < 18 else simulated).append((sample, i))
    print("regular, historical, total labels:", len(regular), len(cursive), len(chars))
    print("train, historical validation, simulated validation:", len(train), len(held_out), len(simulated))
    def tensors(rows):
        x, y = zip(*rows)
        return torch.from_numpy(np.stack(x)).float()[:, None] / 255, torch.tensor(y)
    return chars, tensors(train), tensors(held_out), tensors(simulated)


def classifier(count):
    layers = []
    for a, b in [(1, 16), (16, 32), (32, 64)]:
        layers.extend([nn.Conv2d(a, b, 3, padding=1, bias=False),
                       nn.BatchNorm2d(b), nn.ReLU(), nn.MaxPool2d(2)])
    return nn.Sequential(*layers, nn.Flatten(), nn.Linear(576, 256, bias=False),
                         nn.BatchNorm1d(256), nn.ReLU(), nn.Dropout(.15), nn.Linear(256, count))


@torch.no_grad()
def export(model, chars):
    # Fuse normalization and put output channels together for native CPU inference.
    data = bytearray(b"KINK1" + struct.pack("<I", len(chars)))
    data.extend("".join(chars).encode("utf-32le"))
    for i in (0, 4, 8, 13, 17):
        layer = model[i]
        weight, bias = layer.weight, layer.bias
        if bias is None:
            bn = model[i+1]
            scale = bn.weight / (bn.running_var + bn.eps).sqrt()
            weight = weight * scale.view(-1, *([1] * (weight.ndim - 1)))
            bias = bn.bias - scale * bn.running_mean
        if i == 13:
            weight = weight.reshape(256, 64, 3, 3)
        if weight.ndim == 4:
            weight = weight.permute(2, 3, 1, 0)
        else:
            weight = weight.T
        for array in (bias, weight):
            data.extend(array.numpy().astype("<f4").tobytes())
    OUT.with_suffix(".tmp").write_bytes(data)
    OUT.with_suffix(".tmp").replace(OUT)


@torch.no_grad()
def evaluate(model, samples):
    x, y = samples
    ranks = torch.cat([model(batch).topk(8).indices for batch in x.split(512)])
    correct = ranks == y[:, None]
    return [round(100*correct[:, :k].any(1).float().mean().item(), 2) for k in (1, 8)]


def main():
    torch.manual_seed(107)
    random.seed(107)
    torch.set_num_threads(6)
    chars, (x, y), real, simulated = dataset()
    if "--fixtures" in sys.argv:
        # A small validation slice for exercising the Rust inference path.
        images, labels = real
        with (ROOT / "assets/ink-validation.bin").open("wb") as out:
            for ch in "あいうえおかきくけこ山川日月人天地年時書":
                if ch not in chars:
                    continue
                for i in torch.where(labels == chars.index(ch))[0][:3]:
                    out.write(ch.encode("utf-32le"))
                    out.write((images[i] * 255).round().byte().numpy().tobytes())
        return
    model = classifier(len(chars)).to(memory_format=torch.channels_last)
    opt = torch.optim.AdamW(model.parameters(), lr=.003)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(opt, 16, eta_min=.00015)
    for epoch in range(16):
        start = time.time()
        model.train()
        for idx in torch.randperm(len(x)).split(256):
            if len(idx) < 2:
                continue
            # Vary slant, scale and offset on every pass.
            theta = torch.eye(2, 3) + torch.randn(len(idx), 2, 3) * .065
            grid = F.affine_grid(theta, (len(idx), 1, 24, 24), align_corners=False)
            batch = F.grid_sample(x[idx], grid, align_corners=False)
            loss = F.cross_entropy(model(batch), y[idx])
            opt.zero_grad()
            loss.backward()
            opt.step()
        schedule.step()
        model.eval()
        print(epoch+1, "seconds", round(time.time()-start, 2),
              "historical top 1/8", evaluate(model, real), "simulated", evaluate(model, simulated))
        export(model, chars)


if __name__ == "__main__":
    main()
