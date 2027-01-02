"""Train Kotoba's dedicated upright/italic Latin + reject ('\\0') OCR classifier.

Exports the exact OCR1 binary format read by src/classifier.rs so the primary
6,591-class Japanese model (assets/ocr-model.bin) stays completely untouched.
"""
from pathlib import Path
import os
import random
import string
import struct
import time

import numpy as np
from PIL import Image, ImageDraw, ImageFont
import torch
from torch.nn import functional as F
from train_handwriting import classifier, ROOT


FONTS = Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts"
OUTPUT = ROOT / "assets/ocr-latin-model.bin"
EPOCHS = 24

POSITIVE_FONTS = [
    ("segoeui.ttf", 0, False),
    ("segoeuib.ttf", 0, False),
    ("segoeuii.ttf", 0, True),
    ("segoeuiz.ttf", 0, True),
    ("arial.ttf", 0, False),
    ("arialbd.ttf", 0, False),
    ("ariali.ttf", 0, True),
    ("arialbi.ttf", 0, True),
    ("calibri.ttf", 0, False),
    ("calibrii.ttf", 0, True),
    ("times.ttf", 0, False),
    ("timesi.ttf", 0, True),
    ("georgia.ttf", 0, False),
    ("georgiai.ttf", 0, True),
    ("meiryo.ttc", 0, False),
    ("YuGothM.ttc", 0, False),
    ("NotoSansJP-VF.ttf", 400, False),
    ("NotoSerifJP-VF.ttf", 500, False),
]

TEST_UPRIGHT_FONTS = [("consola.ttf", 0), ("YuGothB.ttc", 0)]
TEST_ITALIC_FONTS = [("consolai.ttf", 0), ("timesbi.ttf", 0)]

JP_NEG_FONTS = [
    ("meiryo.ttc", 0),
    ("NotoSansJP-VF.ttf", 400),
    ("YuGothM.ttc", 0),
    ("NotoSerifJP-VF.ttf", 500),
]

MERGED_PAIRS = [
    "co", "ll", "Th", "Tr", "ai", "rn", "fi", "cl", "rm", "nn", "oo", "ee",
    "Bu", "He", "et", "in", "an", "re", "er", "es", "on", "ti", "te", "at",
    "al", "st", "en", "it", "mp", "pu", "ut", "di", "ig", "ra", "le", "ul",
    "ni", "NI", "JH", "fl", "ff", "tt", "rr", "vv", "ww", "oe", "ae", "ct",
]


def alphabet():
    # '\0' is the NON-LATIN / merged-blob reject class (always sorted first).
    return sorted(set("\0" + string.ascii_letters + string.digits + "\"'()-/.,"))


def normalize(img, edge=60):
    bbox = img.point([0] * edge + [255] * (256 - edge)).getbbox()
    if bbox is None:
        return None
    img = img.crop(bbox)
    w0, h0 = img.size
    if w0 < 1 or h0 < 1:
        return None
    scale = 21 / max(w0, h0)
    w, h = [max(1, round(s * scale)) for s in (w0, h0)]
    out = Image.new("L", (24, 24))
    out.paste(img.resize((w, h), Image.Resampling.BILINEAR), ((25 - w) // 2, (25 - h) // 2))
    return np.asarray(out)


def render_glyph(font, text, italic_shear=0.0):
    pad = 8
    size = font.size if hasattr(font, "size") else 32
    canvas = Image.new("L", (max(32, int(size * (len(text) + 1.5))), max(32, int(size * 2))), 0)
    draw = ImageDraw.Draw(canvas)
    draw.text((pad, pad // 2), text, font=font, fill=255)
    if italic_shear != 0.0:
        # Forward italic slant when italic_shear > 0; negative simulates deskew.
        canvas = canvas.transform(
            canvas.size,
            Image.Transform.AFFINE,
            (1.0, italic_shear, -italic_shear * canvas.size[1] * 0.5, 0.0, 1.0, 0.0),
            resample=Image.Resampling.BILINEAR,
        )
    return normalize(canvas, 50)


def load_font(filename, size, weight=0):
    path = FONTS / filename
    if not path.exists():
        return None
    font = ImageFont.truetype(str(path), size)
    if weight:
        font.set_variation_by_axes([weight])
    return font


def common_jp_chars():
    chars = set("「」『』、。・（）【】％：！？〜ー々〇")
    for c in range(0x3041, 0x30f7):
        if c <= 0x3094 or c >= 0x30a1:
            chars.add(chr(c))
    kanji = []
    for line in (ROOT / "assets/ja_50k.txt").read_text(encoding="utf8").splitlines():
        word, _, _ = line.rpartition(" ")
        for ch in word:
            if "\u4e00" <= ch <= "\u9fff" and ch not in chars:
                chars.add(ch)
                kanji.append(ch)
                if len(kanji) >= 1200:
                    return sorted(chars)
    return sorted(chars)


def build_positives(chars, pos_labels):
    xs, ys, is_ital = [], [], []
    sizes = (14, 18, 28, 48)
    for filename, weight, italic in POSITIVE_FONTS:
        for sz in sizes:
            font = load_font(filename, sz, weight)
            if font is None:
                continue
            for idx, ch in pos_labels:
                arr = render_glyph(font, ch)
                if arr is not None:
                    xs.append(arr)
                    ys.append(idx)
                    is_ital.append(italic)
    return xs, ys, is_ital


def build_negatives(jp_chars, latin_pair_fonts):
    rng = random.Random(2027)
    xs = []
    # 1. Japanese kanji/kana/punctuation (both upright and sheared to simulate deskewed JP)
    for filename, weight in JP_NEG_FONTS:
        font_hi = load_font(filename, 28, weight)
        font_lo = load_font(filename, 16, weight)
        if font_hi is None or font_lo is None:
            continue
        subset = list(jp_chars)
        rng.shuffle(subset)
        for ch in subset[:900]:
            for font, shear in ((font_hi, 0.0), (font_hi, -0.22), (font_lo, 0.0)):
                arr = render_glyph(font, ch, italic_shear=shear)
                if arr is not None:
                    xs.append(arr)
    # 2. Synthetic touching two-letter blobs (encourage DP to split merged pairs)
    for filename, weight, italic in latin_pair_fonts:
        for sz in (16, 24, 36):
            font = load_font(filename, sz, weight)
            if font is None:
                continue
            for pair in MERGED_PAIRS:
                arr = render_glyph(font, pair, italic_shear=0.18 if (not italic and rng.random() < 0.4) else 0.0)
                if arr is not None:
                    xs.append(arr)
    # 3. Left/right halves of random kanji to reject split kanji radicals
    for filename, weight in JP_NEG_FONTS[:2]:
        font = load_font(filename, 24, weight)
        if font is None:
            continue
        for ch in rng.sample(jp_chars, min(350, len(jp_chars))):
            arr = render_glyph(font, ch)
            if arr is None:
                continue
            mid = 12
            for part in (arr[:, :mid], arr[:, mid:]):
                norm = normalize(Image.fromarray(part), 50)
                if norm is not None:
                    xs.append(norm)
    return xs


def build_test_set(pos_labels, jp_chars, fonts, shear=0.0):
    xs, ys = [], []
    for filename, weight in fonts:
        for sz in (16, 24):
            font = load_font(filename, sz, weight)
            if font is None:
                continue
            for idx, ch in pos_labels:
                arr = render_glyph(font, ch, italic_shear=shear)
                if arr is not None:
                    xs.append(arr)
                    ys.append(idx)
    return xs, ys


def augment(x, is_pos):
    n = len(x)
    theta = torch.eye(2, 3).repeat(n, 1, 1) + torch.randn(n, 2, 3) * 0.03
    if is_pos.any():
        # Mix upright, residual forward italic, and slight over-deskew.
        pick = is_pos & (torch.rand(n) < 0.45)
        if pick.any():
            theta[pick, 0, 1] += -0.08 + torch.rand(int(pick.sum())) * 0.34
    theta[:, :, 2] *= 1.6
    grid = F.affine_grid(theta, x.shape, align_corners=False)
    x = F.grid_sample(x, grid, align_corners=False)
    k = n // 6
    if k:
        size = int(torch.randint(12, 21, ()).item())
        small = F.interpolate(x[:k], size, mode="bilinear")
        x[:k] = F.interpolate(small, 24, mode="bilinear")
        x[k:2 * k] += 0.22 * F.max_pool2d(x[k:2 * k], 3, 1, 1)
    return ((x - 0.18) * (0.82 + torch.rand(n, 1, 1, 1) * 0.95) + 0.18).clamp_(0, 1)


@torch.no_grad()
def export(model, chars):
    data = bytearray(b"OCR1" + struct.pack("<I", len(chars)))
    data.extend("".join(chars).encode("utf-32le"))
    for i in (0, 4, 8, 13, 17):
        layer = model[i]
        if layer.bias is None:
            layer = torch.nn.utils.fusion.fuse_conv_bn_eval(layer, model[i + 1])
        weight = layer.weight
        if i == 13:
            weight = weight.reshape(256, 64, 3, 3)
        weight = weight.permute(2, 3, 1, 0) if weight.ndim == 4 else weight.T
        for a in (layer.bias, weight):
            data.extend(a.numpy().astype("<f4").tobytes())
    tmp = OUTPUT.with_suffix(".tmp")
    tmp.write_bytes(data)
    tmp.replace(OUTPUT)
    print("Exported", OUTPUT, f"({len(data):,} bytes)", flush=True)


def main():
    torch.manual_seed(2027)
    torch.set_num_threads(6)
    chars = alphabet()
    assert chars[0] == "\0"
    pos_labels = [(i, ch) for i, ch in enumerate(chars) if ch != "\0"]
    print(f"{len(chars)} classes ({len(pos_labels)} Latin/punct + '\\0' reject)", flush=True)

    pos_x, pos_y, _ = build_positives(chars, pos_labels)
    jp_chars = common_jp_chars()
    neg_x = build_negatives(jp_chars, POSITIVE_FONTS[:10])
    print(f"Train samples: {len(pos_x)} positive, {len(neg_x)} negative", flush=True)

    # Split a small held-out negative slice for rejection accuracy reporting.
    rng = random.Random(99)
    rng.shuffle(neg_x)
    val_neg = neg_x[:1000]
    train_neg = neg_x[1000:]

    x_pos = torch.from_numpy(np.stack(pos_x))[:, None].float() / 255
    y_pos = torch.tensor(pos_y, dtype=torch.long)
    x_neg = torch.from_numpy(np.stack(train_neg))[:, None].float() / 255
    y_neg = torch.zeros(len(train_neg), dtype=torch.long)

    test_up_x, test_up_y = build_test_set(pos_labels, jp_chars, TEST_UPRIGHT_FONTS, shear=0.0)
    test_it_x, test_it_y = build_test_set(pos_labels, jp_chars, TEST_ITALIC_FONTS, shear=0.0)
    t_up_x = torch.from_numpy(np.stack(test_up_x))[:, None].float() / 255
    t_up_y = torch.tensor(test_up_y, dtype=torch.long)
    t_it_x = torch.from_numpy(np.stack(test_it_x))[:, None].float() / 255
    t_it_y = torch.tensor(test_it_y, dtype=torch.long)
    t_neg_x = torch.from_numpy(np.stack(val_neg))[:, None].float() / 255

    all_x = torch.cat([x_pos, x_neg])
    all_y = torch.cat([y_pos, y_neg])
    all_pos = all_y != 0

    model = classifier(len(chars)).to(memory_format=torch.channels_last)
    opt = torch.optim.AdamW(model.parameters(), lr=0.003)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(opt, EPOCHS, eta_min=0.00015)

    for epoch in range(EPOCHS):
        start = time.time()
        model.train()
        # Balance positives and negatives evenly each epoch.
        n_pos = len(x_pos)
        neg_pick = torch.randint(0, len(x_neg), (min(n_pos // 2, len(x_neg)),)) + n_pos
        indices = torch.cat([torch.arange(n_pos), neg_pick])
        for idx in indices[torch.randperm(len(indices))].split(256):
            loss = F.cross_entropy(model(augment(all_x[idx], all_pos[idx])), all_y[idx])
            opt.zero_grad()
            loss.backward()
            opt.step()
        schedule.step()
        if (epoch + 1) in (1, 5, 10, 15, 20, EPOCHS):
            model.eval()
            with torch.no_grad():
                def acc(tx, ty):
                    pred = torch.cat([model(b).argmax(1) for b in tx.split(256)])
                    return 100.0 * (pred == ty).float().mean().item()
                up_acc = acc(t_up_x, t_up_y)
                it_acc = acc(t_it_x, t_it_y)
                neg_acc = acc(t_neg_x, torch.zeros(len(t_neg_x), dtype=torch.long))
            print(
                f"epoch {epoch+1:2d} ({time.time()-start:.1f}s): "
                f"upright={up_acc:.2f}% italic={it_acc:.2f}% reject={neg_acc:.2f}%",
                flush=True,
            )

    export(model, chars)


if __name__ == "__main__":
    main()
