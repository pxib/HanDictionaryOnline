"""Adapt the last layer of Kotoba's classifier without changing pen signatures."""
import argparse
import copy
import hashlib
import io
from pathlib import Path
import random
import struct
import tarfile

import numpy as np
from PIL import Image
import torch
from torch import nn
from torch.nn import functional as F

import train_handwriting as base


def normalize(image):
    # Match the aspect ratio correction and 74/96 working area of the pen pad.
    ink = image.crop(image.getbbox())
    longest = max(ink.size)
    size = tuple(max(1, round(74 * v / (.55 * longest + .45 * v))) for v in ink.size)
    canvas = Image.new("L", (96, 96))
    canvas.paste(ink.resize(size), tuple((96-v)//2 for v in size))
    return np.array(canvas.resize((24, 24), Image.Resampling.BOX))


def etl9b(chars, path):
    """Read the TSV/PNG repack, keeping whole sheets together in each split."""
    with path.open("rb") as archive:
        digest = hashlib.file_digest(archive, "sha256").hexdigest()
    if digest != "5134d242942f1a6233ad5ab2ca17482c23040a8db7989418424e4e476c298c83":
        raise ValueError("Expected the v0.0.5 ETL9B archive")
    with tarfile.open(path, "r|gz") as archive:
        for member in archive:
            if member.name == "repacked_etl9b/images.bin":
                images = archive.extractfile(member).read()
            if member.name == "repacked_etl9b/metadata.tsv":
                rows = archive.extractfile(member).read().decode("utf8").splitlines()[1:]
    index = {ch: i for i, ch in enumerate(chars)}
    # The final 3,036 records restart the sheet numbers at 1. Stop at the
    # published 200 sets instead of mixing those records into the split.
    x = np.empty((607200, 24, 24), dtype=np.uint8)
    y = np.empty(len(x), dtype=np.int64)
    sheets = np.empty(len(x), dtype=np.int32)
    for i, row in enumerate(rows[:len(x)]):
        ch, _, _, _, start, end, sheet, _ = row.split("\t")
        with Image.open(io.BytesIO(images[int(start):int(end)]), formats=["PNG"]) as im:
            x[i] = normalize(im.convert("L"))
        y[i], sheets[i] = index[ch], int(sheet)
        if (i+1) % 121440 == 0:
            print("ETL9B images", i+1)
    result = []
    for lo, hi in [(0, 3200), (3200, 3600), (3600, 4000)]:
        keep = (sheets > lo) & (sheets <= hi)
        values, counts = np.unique(y[keep], return_counts=True)
        if len(values) != 3036 or not np.all(counts == (hi-lo)//20):
            raise ValueError("Incomplete ETL9B split")
        result.append((torch.from_numpy(x[keep])[:, None], torch.from_numpy(y[keep])))
    return result


@torch.no_grad()
def read_network(data, chars):
    """Decode the fused KINK1 filters and preserve all alternate-style outputs."""
    if data[:5] != b"KINK1":
        raise ValueError("Not a KINK1 model")
    count = struct.unpack_from("<I", data, 5)[0]
    labels = data[9:9+4*count].decode("utf-32le")
    if sorted(set(labels)) != chars or list(labels) != sorted(labels):
        raise ValueError("Model and training labels differ")
    values = torch.from_numpy(np.frombuffer(data[9+4*count:], dtype="<f4").copy())
    layers = []
    for i, (a, b) in enumerate([(1, 16), (16, 32), (32, 64), (576, 256), (256, count)]):
        layer = nn.Conv2d(a, b, 3, padding=1) if i < 3 else nn.Linear(a, b)
        n = layer.weight.numel()
        bias, w, values = values.split([b, n, len(values)-b-n])
        if i < 4:
            w = w.reshape(3, 3, -1, b).permute(3, 2, 0, 1)
        else:
            w = w.reshape(a, b).T
        layer.weight.copy_(w.reshape_as(layer.weight))
        layer.bias.copy_(bias)
        if i == 3:
            layers.append(nn.Flatten())
        layers.append(layer)
        if i < 4:
            layers.append(nn.ReLU())
        if i < 3:
            layers.append(nn.MaxPool2d(2))
    if len(values):
        raise ValueError("Unexpected trailing model weights")
    net = nn.Sequential(*layers).eval().to(memory_format=torch.channels_last)
    return net[:-1], net[-1], labels


def base_model(data):
    # An adapted model retains its unmodified base classifier as a prefix.
    if data.startswith(b"KINK2"):
        count = struct.unpack_from("<I", data, 5)[0]
        extra = 4 * (257 * 48 + 49 + 257 * count)
        return b"KINK1" + data[5:-extra]
    return data


@torch.no_grad()
def encode(net, samples):
    images, labels = samples
    return torch.cat([net(b.float() / 255 if b.dtype == torch.uint8 else b)
                      for b in images.split(512)]), labels


@torch.no_grad()
def evaluate(head, labels, tests):
    # Collapse repeated style outputs to the same class, as in Rust.
    unique = torch.tensor([labels.index(c) for c in sorted(set(labels))])
    extra = [(j, labels.index(c)) for j, c in enumerate(labels) if j and labels[j-1] == c]
    for name, (x, y) in tests.items():
        hits = []
        for h, target in zip(x.split(512), y.split(512)):
            scores = head(h)
            for j, i in extra:
                scores[:, i] = torch.maximum(scores[:, i], scores[:, j])
            ranks = scores[:, unique].topk(16).indices
            hits.append(ranks == target[:, None])
        hit = torch.cat(hits)
        print(name, len(y), [int(hit[:, :k].any(1).sum()) for k in (1, 8, 16)])


def style_network():
    return nn.Sequential(nn.Linear(256, 48), nn.ReLU(), nn.Linear(48, 1))


def train_gate(original, etl):
    # Roughly balance the sources. Only training sheets contribute.
    torch.manual_seed(831)
    x = torch.cat((original, etl[::3]))
    y = torch.cat((torch.zeros(len(original)), torch.ones(len(etl[::3]))))
    gate = style_network()
    opt = torch.optim.AdamW(gate.parameters(), lr=.004)
    for epoch in range(10):
        if epoch == 7:
            opt.param_groups[0]["lr"] = .0008
        for idx in torch.randperm(len(x)).split(1024):
            opt.zero_grad()
            loss = F.binary_cross_entropy_with_logits(gate(x[idx])[:, 0], y[idx])
            loss.backward()
            opt.step()
    return gate.eval()


def train_modern(head, labels, original, etl):
    # Replay the original examples so kana and less common labels still compete.
    torch.manual_seed(224)
    x, y = (torch.cat(pair) for pair in zip(etl, original))
    ids = torch.tensor([labels.index(c) for c in sorted(set(labels))])
    y = ids[y]
    variants = [j for j in range(1, len(labels)) if labels[j-1] == labels[j]]
    modern = copy.deepcopy(head)
    modern.bias.requires_grad_(False)
    opt = torch.optim.Adam([modern.weight], lr=.0013)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(opt, 6, eta_min=.00012)
    for epoch in range(6):
        for idx in torch.randperm(len(x)).split(1024):
            opt.zero_grad()
            logits = modern(x[idx])
            # Alternate forms such as looped 光 keep their separately learned weights.
            logits[:, variants] = -torch.inf
            loss = F.cross_entropy(logits, y[idx])
            loss.backward()
            opt.step()
        schedule.step()
        print("ETL9B pass", epoch+1)
    return modern.eval()


@torch.no_grad()
def export(path, original, gate, modern):
    data = bytearray(b"KINK2" + original[5:])
    for layer in (gate[0], gate[2], modern):
        for array in (layer.bias, layer.weight.T):
            if not torch.isfinite(array).all():
                raise ValueError("Non-finite network parameters")
            data.extend(array.numpy().astype("<f4").tobytes())
    path.with_suffix(".tmp").write_bytes(data)
    path.with_suffix(".tmp").replace(path)


def write_test_records(chars, test):
    # Keep these AIST images in the ignored training folder, never in assets.
    images, labels = test
    with (base.DATA / "etl9b-test.bin").open("wb") as out:
        for image, label in zip(images.numpy(), labels.tolist()):
            out.write(chars[label].encode("utf-32le"))
            out.write(image.tobytes())


def main():
    parser = argparse.ArgumentParser(description=__doc__)
    parser.add_argument("--archive", type=Path, default=base.DATA / "repacked_etl9b.tar.gz")
    parser.add_argument("--model", type=Path, default=base.OUT)
    parser.add_argument("--out", type=Path, default=base.DATA / "ink-etl9b.bin")
    args = parser.parse_args()
    random.seed(107)
    torch.set_num_threads(6)
    chars, replay, historical, simulated = base.dataset()
    data = base_model(args.model.read_bytes())
    net, head, labels = read_network(data, chars)
    original = encode(net, replay)
    del replay
    training, validation, test = etl9b(chars, args.archive)
    write_test_records(chars, test)
    etl = encode(net, training)
    del training
    modern = train_modern(head, labels, original, etl)
    torch.set_num_threads(3)
    gate = train_gate(original[0], etl[0])
    torch.set_num_threads(6)

    def combined(h):
        score = head(h)
        mix = .25 + .75 * gate(h).sigmoid()
        return score + mix * (modern(h) - score)

    checks = {"historical": encode(net, historical), "simulated": encode(net, simulated),
              "ETL9B validation": encode(net, validation), "ETL9B test": encode(net, test)}
    print("Base model hits at 1/8/16")
    evaluate(head, labels, checks)
    print("Adapted model hits at 1/8/16")
    evaluate(combined, labels, checks)
    export(args.out, data, gate, modern)
    print("Saved", args.out)


if __name__ == "__main__":
    main()


