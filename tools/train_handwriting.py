"""Build the shared raster classifier. Input files and credits in assets/SOURCES.md.

Uses public datasets and synthetic pen paths. No user profile is needed.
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
EPOCHS = 26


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


def render(strokes, variant, *, freehand=False):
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
    if freehand:
        # Simulate a tilted writing axis and uneven component spacing.
        slant, slope = random.gauss(0, .10), random.gauss(0, .06)
        width = random.choice([4, 5, 5, 6])
    last = None
    for line in lines:
        dx, dy = random.gauss(0, 1.6), random.gauss(0, 1.6)
        path = [(round(48 + (x-cx)*sx + dx + random.gauss(0, .65)),
                 round(48 + (y-cy)*sy + dy + random.gauss(0, .65))) for x, y in line]
        if freehand:
            shift_x, shift_y = random.gauss(0, 2), random.gauss(0, 2)
            path = [(round(x + shift_x + slant*(y-48)),
                     round(y + shift_y + slope*(x-48))) for x, y in path]
        if variant % 3 == 1 and len(path) > 4:
            path = path[:-1:2] + path[-1:]
        if last and random.random() < (variant % 5) * .14:
            pen.line([last, path[0]], fill=255, width=width if freehand else width-1)
        pen.line(path, fill=255, width=width, joint="curve")
        if freehand:
            # The native rasterizer stamps the pen even for a tap.
            r = (width - 1) / 2
            for x, y in (path[0], path[-1]):
                pen.ellipse((x-r, y-r, x+r, y+r), fill=255)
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
    # Draw the extra training examples after the original split so the
    # historical shuffle and both validation sets stay identical across runs.
    for i, ch in enumerate(chars):
        if ch in regular:
            sources = regular[ch]
            for j in range(12):
                train.append((render(sources[j % len(sources)], j, freehand=True), i))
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


def looped_light(count, seed):
    """Generate joined 光 with an upper loop, retraced bar and swept legs."""
    random.seed(seed)
    images = []
    for _ in range(count):
        mid = random.randint(40, 57)
        left = random.randint(8, 26)
        right = random.randint(69, 89)
        heel = random.randint(50, 69)
        bar = random.randint(37, 55)
        strokes = [
            [(mid, 4), (mid+3, bar-9), (mid, bar-6), (left, bar-16)],
            [(left, bar-16), (left+7, bar-23), (mid, bar-28),
             (right, bar-28), (right-3, bar-19), (right-13, bar-10), (mid, bar)],
            [(mid, bar), (3, bar+9), (mid-3, bar)],
            [(mid-3, bar), (14, 85), (7, 97), (16, 94),
             (heel-8, bar+18), (heel, bar+15)],
            [(heel, bar+15), (heel+12, 86), (84, 92), (98, 93)],
        ]
        images.append(render(strokes, 5, freehand=True))
    return torch.from_numpy(np.stack(images)).float()[:, None] / 255


def train_variant(model, chars, training, ch, drawings):
    # Freeze all existing features and scores. Learn one more output for a
    # distinct writing style so the standard form keeps its original score.
    model.eval()
    index = chars.index(ch)

    @torch.no_grad()
    def features(images, rank):
        hidden, limits = [], []
        for batch in images.split(512):
            h = model[:-1](batch)
            logits = model[-1](h)
            logits[:, index] = -torch.inf
            hidden.append(h)
            limits.append(logits.topk(rank).values[:, -1])
        return torch.cat(hidden), torch.cat(limits)

    background, cutoff = features(training, 16)
    positive, best = features(drawings, 1)
    weight = torch.zeros(positive.size(1), requires_grad=True)
    opt = torch.optim.LBFGS([weight], max_iter=80, line_search_fn="strong_wolfe")

    def closure():
        opt.zero_grad()
        # Squared hinge loss. Clear the best competitor on the new style,
        # and stay below the candidate list on the original training set.
        misses = (best + 14 - positive @ weight).relu()
        false_hits = (background @ weight - (cutoff - 5)).relu()
        loss = misses.square().sum() + false_hits.square().sum() + 10 * weight.square().sum()
        loss.backward()
        return loss

    opt.step(closure)
    return index, weight.detach()


@torch.no_grad()
def export(model, chars, variant):
    # Repeated labels are adjacent. Native inference takes their maximum.
    index, extra = variant
    at = index + 1
    chars = chars[:at] + [chars[index]] + chars[at:]
    # Fuse normalization and put output channels together for native CPU inference.
    data = bytearray(b"KINK1" + struct.pack("<I", len(chars)))
    data.extend("".join(chars).encode("utf-32le"))
    for i in (0, 4, 8, 13, 17):
        layer = model[i]
        weight, bias = layer.weight, layer.bias
        if i == 17:
            weight = torch.cat((weight[:at], extra[None], weight[at:]))
            bias = torch.cat((bias[:at], bias.new_zeros(1), bias[at:]))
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
def evaluate(model, samples, variant=None):
    x, y = samples
    def predict(batch):
        h = model[:-1](batch)
        logits = model[-1](h)
        if variant is not None:
            index, weight = variant
            logits[:, index] = torch.maximum(logits[:, index], h @ weight)
        return logits.topk(8).indices
    ranks = torch.cat([predict(batch) for batch in x.split(512)])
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
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(opt, EPOCHS, eta_min=.00015)
    for epoch in range(EPOCHS):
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
    variant = train_variant(model, chars, x, "光", looped_light(1200, seed=44))
    check = looped_light(500, seed=77), torch.full((500,), chars.index("光"))
    print("looped 光 before/after", evaluate(model, check), evaluate(model, check, variant))
    print("with variant: historical", evaluate(model, real, variant),
          "simulated", evaluate(model, simulated, variant))
    export(model, chars, variant)


if __name__ == "__main__":
    main()
