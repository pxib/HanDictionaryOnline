"""Train Kotoba's printed Japanese classifier. See assets/SOURCES.md."""
from pathlib import Path
import os
import string
import subprocess
import struct
import sys
import time

import numpy as np
from PIL import Image, ImageDraw, ImageFont
import torch
from torch.nn import functional as F
from train_handwriting import classifier, ROOT


FONTS = Path(os.environ.get("WINDIR", "C:/Windows")) / "Fonts"
TRAIN = [("NotoSansJP-VF.ttf", 400), ("NotoSerifJP-VF.ttf", 500),
         ("NotoSansJP-VF.ttf", 750), ("BIZ-UDGothicR.ttc", 0),
         ("meiryo.ttc", 0), ("yumin.ttf", 0), ("msgothic.ttc", 0),
         ("BIZ-UDMinchoM.ttc", 0)]
TEST = "YuGothM.ttc"
OUTPUT = ROOT / "assets/ocr-model.bin"
EPOCHS = 22


def alphabet():
    # JIS X 0208 kanji rows. Small kana use the full-size label and are
    # disambiguated by relative size and position in the line at runtime.
    jis = "".join(bytes([row, col]).decode("euc_jp", "ignore")
                  for row in range(0xb0, 0xf5) for col in range(0xa1, 0xff))
    kana = "".join(chr(c) for c in range(0x3041, 0x30f7)
                   if (c <= 0x3094 or c >= 0x30a1)
                   and chr(c) not in "ぁぃぅぇぉゃゅょっゎァィゥェォャュョッヮヵヶ")
    return sorted(set(jis + kana + string.ascii_letters + string.digits
                      + "々〇ー、。！？「」『』（）・〜：％＆…【】“”＋／＝"))


def raster(font, ch):
    mask = font.getmask(ch, mode="L")
    img = Image.frombytes("L", mask.size, bytes(mask))
    return normalize(img, 60)


def normalize(img, edge):
    img = img.crop(img.point([0]*edge + [255]*(256-edge)).getbbox())
    scale = 21 / max(img.size)
    w, h = [max(1, round(s * scale)) for s in img.size]
    out = Image.new("L", (24, 24))
    out.paste(img.resize((w, h), Image.Resampling.BILINEAR), ((25-w)//2, (25-h)//2))
    return np.asarray(out)


def windows_samples(chars):
    folder = ROOT / "target/ocr-training"
    folder.mkdir(exist_ok=True, parents=True)
    (folder / "labels.txt").write_text("".join(chars), encoding="utf8")
    subprocess.run(["powershell.exe", "-NoProfile", "-NonInteractive", "-File",
                    str(ROOT / "tools/render_ocr.ps1"), str(folder)], check=True)
    for size in (12, 14, 16, 19):
        for weight in ("Normal", "Bold"):
            sheet = Image.open(folder / f"{size}-{weight}.png").convert("L")
            ink = sheet.point([min(255, round((255-p)*1.2)) for p in range(256)])
            tiles = []
            for i in range(len(chars)):
                x, y = (i%100)*40, (i//100)*40
                tiles.append(normalize(ink.crop((x,y,x+40,y+40)), 90))
            yield torch.from_numpy(np.stack(tiles))[:, None].float()/255


def render(chars, filename, weight=0):
    font = ImageFont.truetype(str(FONTS / filename), 48)
    if weight:
        font.set_variation_by_axes([weight])
    print("Rendering", filename, weight, flush=True)
    return torch.from_numpy(np.stack([raster(font, ch) for ch in chars]))[:, None].float()/255


def augment(x):
    # Subpixel crop differences, small fonts, contrast, outlines and shadows.
    n = len(x)
    theta = torch.eye(2, 3) + torch.randn(n, 2, 3) * .027
    theta[:, :, 2] *= 1.7
    grid = F.affine_grid(theta, x.shape, align_corners=False)
    x = F.grid_sample(x, grid, align_corners=False)
    k = n // 6
    if k:
        size = int(torch.randint(13, 22, ()).item())
        small = F.interpolate(x[:k], size, mode="bilinear")
        x[:k] = F.interpolate(small, 24, mode="bilinear")
        x[k:2*k] += .25 * F.max_pool2d(x[k:2*k], 3, 1, 1)
        x[2*k:3*k, :, 1:, 1:] += .28 * x[2*k:3*k, :, :-1, :-1].clone()
    return ((x - .18) * (.85 + torch.rand(n, 1, 1, 1) * .95) + .18).clamp_(0, 1)


@torch.no_grad()
def export(model, chars):
    data = bytearray(b"OCR1" + struct.pack("<I", len(chars)))
    data.extend("".join(chars).encode("utf-32le"))
    for i in (0, 4, 8, 13, 17):
        layer = model[i]
        if layer.bias is None:
            layer = torch.nn.utils.fusion.fuse_conv_bn_eval(layer, model[i+1])
        weight = layer.weight
        if i == 13:
            weight = weight.reshape(256, 64, 3, 3)
        weight = weight.permute(2, 3, 1, 0) if weight.ndim == 4 else weight.T
        for a in (layer.bias, weight):
            data.extend(a.numpy().astype("<f4").tobytes())
    OUTPUT.with_suffix(".tmp").write_bytes(data)
    OUTPUT.with_suffix(".tmp").replace(OUTPUT)


def main():
    torch.manual_seed(208)
    torch.set_num_threads(6)
    chars = alphabet()
    print(len(chars), "classes")
    x = torch.cat([render(chars, *face) for face in TRAIN] + list(windows_samples(chars)))
    test = render(chars, TEST)
    y = torch.arange(len(chars)).repeat(len(x)//len(chars))
    frequent = torch.where(torch.tensor([ord(c) < 0x4e00 for c in chars]))[0]
    model = classifier(len(chars)).to(memory_format=torch.channels_last)
    opt = torch.optim.AdamW(model.parameters(), lr=.003)
    schedule = torch.optim.lr_scheduler.CosineAnnealingLR(opt, EPOCHS, eta_min=.00015)
    for epoch in range(EPOCHS):
        start = time.time()
        model.train()
        # Sample ten faces per label per epoch. Revisit common kana,
        # punctuation, digits and letters more often.
        labels = torch.cat([torch.arange(len(chars)), frequent.repeat(3)])
        faces = torch.rand(len(x)//len(chars), len(labels)).argsort(0)[:10]
        indices = (faces*len(chars)+labels).flatten()
        for idx in indices[torch.randperm(len(indices))].split(256):
            loss = F.cross_entropy(model(augment(x[idx])), y[idx])
            opt.zero_grad()
            loss.backward()
            opt.step()
        schedule.step()
        model.eval()
        with torch.no_grad():
            labels = torch.cat([model(batch).argmax(1) for batch in test.split(256)])
            hits = (labels == torch.arange(len(chars))).sum().item()
        print(epoch+1, round(time.time()-start, 1), "seconds, held-out", hits, "/", len(chars), flush=True)
    export(model, chars)


def fixtures():
    """Render complete lines independently of the training rasterizer."""
    folder = ROOT / "target/ocr-validation"
    folder.mkdir(parents=True, exist_ok=True)
    def panel(filename, face, size, lines, spacing):
        font = ImageFont.truetype(str(FONTS / face), size)
        crop = Image.new("L", (size*16, size*(1+round(len(lines)*spacing))), 255)
        draw = ImageDraw.Draw(crop)
        for i, line in enumerate(lines):
            draw.text((10, size+i*size*spacing), line, font=font, anchor="lm", fill=0)
        crop.save(ROOT / "assets" / filename)

    for size in (12, 16):
        panel(f"ocr-small-{size}.png", "meiryo.ttc", size,
              ["日本語の辞書", "東京駅から電車に乗る。", "第123回", "ニュースを読む", "NHKとABC"], 1.6)
    panel("ocr-mincho.png", "msmincho.ttc", 16,
          ["第3838回", "目と日、日と目", "2026年12月30日"], 2)
    panel("ocr-mixed.png", TEST, 16,
          ["東京駅からJRに乗る。", "路線バスで市中心部へ", "「チケット」と「カード」",
           "外部の組織と協力する", "小さいジャムとスープ", "ワインとアイスを買う",
           "税率は9.9％です。", "ネットワークを調べる", "ニュースを読む",
           "「テスト」を始めます。", "チョコレートとケーキ"], 2)
    # Smaller raised text in a lighter shade simulates a reference link.
    main = ImageFont.truetype(str(FONTS / "meiryo.ttc"), 20)
    small = ImageFont.truetype(str(FONTS / "meiryo.ttc"), 16)
    references = Image.new("L", (300, 180), 255)
    draw = ImageDraw.Draw(references)
    for i, (before, note, after) in enumerate([
            ("ついている", "[14]", "と書いてある。"),
            ("日本語", "[注釈 2]", "の辞書"),
            ("電車は", "[3]", "時速90km/h"),
            ("【交通】", "", "AIとJR")]):
        x, y = 8, 20 + i * 40
        for text, font, offset, ink in [(before, main, 0, 0), (note, small, -6, 72),
                                        (after, main, 0, 0)]:
            draw.text((x, y + offset), text, font=font, fill=ink, anchor="lm")
            x += draw.textlength(text, font=font)
    references.save(ROOT / "assets/ocr-references.png")
    with (folder / "lines.tsv").open("w", encoding="utf8") as out:
        for face in (TEST, "msmincho.ttc"):
            for size in (16, 24, 36, 48):
                font = ImageFont.truetype(str(FONTS / face), size)
                for n, lines in enumerate([
                        ["日本語を勉強する"], ["猫が魚を食べました。", "明日は学校へ行く"],
                        ["東京駅", "新幹線"], ["あいうえお", "カタカナ"],
                        ["辞書で調べる"], ["今日はいい天気です。"],
                        ["図書館で本を読む。"], ["コーヒーとケーキ"], ["第123回"],
                        ["こんにちは！"], ["小さい猫と大きい犬"], ["ちょっと待って"]]):
                    vertical = n in (2, 4, 6)
                    length = max(map(len, lines)) * size
                    breadth = (len(lines)-1) * (size * 3//2) + size
                    w, h = (breadth, length) if vertical else (length, breadth)
                    im = Image.new("L", (w+26, h+26), 35 if n%2 else 245)
                    draw = ImageDraw.Draw(im)
                    for i, line in enumerate(lines):
                        offset = i * (size * 3//2)
                        if vertical:
                            for j, ch in enumerate(line):
                                draw.text((w+13-size//2-offset, 13+size//2+j*size),
                                          ch, fill=25, font=font, anchor="mm")
                        else:
                            draw.text((13, 13+size//2+offset), line, font=font,
                                      anchor="lm", fill=235 if n%2 else 25)
                    filename = f"{face}-{size}-{n}.png"
                    im.save(folder / filename)
                    print(filename, "|".join(lines), sep="\t", file=out)
                    if face == TEST and size == 36 and n in (1, 2):
                        im.save(ROOT / "assets" / ("ocr-vertical.png" if vertical else "ocr-horizontal.png"))


if __name__ == "__main__":
    fixtures() if "--fixtures" in sys.argv else main()
