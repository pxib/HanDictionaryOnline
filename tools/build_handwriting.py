"""Convert KanjiVG (Ulrich Apel, CC BY-SA 3.0, https://kanjivg.tagaini.net/)
to recognition polylines and preview curves. See assets/SOURCES.md for the source release.
"""
import gzip
import json
import re
import xml.etree.ElementTree as ET
import zipfile
from pathlib import Path

root = Path(__file__).resolve().parents[1]


def flatten(a, b, c, d, points):
    # Subdivide until the cubic differs from its chord by less than a pixel.
    if max(abs(a - 2*b + c), abs(b - 2*c + d)) < 0.9:
        points.append(d)
        return
    ab, bc, cd = (a+b)/2, (b+c)/2, (c+d)/2
    left, right = (ab+bc)/2, (bc+cd)/2
    mid = (left+right)/2
    flatten(a, ab, left, mid, points)
    flatten(mid, right, cd, d, points)


def stroke(path):
    # The XML release uses only moves, cubic curves and smooth cubics.
    tokens = re.findall(r"[A-Za-z]|-?(?:\d*\.)?\d+", path)
    assert tokens.pop(0) in ("M", "m")

    def pair():
        return complex(float(tokens.pop(0)), float(tokens.pop(0)))

    start = control = pair()
    points = [start]
    curve = [start]
    while tokens:
        if tokens[0].isalpha():
            command = tokens.pop(0)
            assert command in ("C", "c", "S", "s")
        offset = start if command.islower() else 0
        first = 2*start-control if command.lower() == "s" else offset+pair()
        control, end = offset+pair(), offset+pair()
        flatten(start, first, control, end, points)
        curve.extend((first, control, end))
        start = end
    # Keep the recognizer's grid unchanged. Playback needs the original
    # control points, stored in hundredths of a KanjiVG unit.
    return ([[round(p.real), round(p.imag)] for p in points],
            [[round(p.real * 100), round(p.imag * 100)] for p in curve])


characters = {}
curves = {}
with gzip.open(root / "target/kanjivg-20260714.xml.gz") as source:
    for _, item in ET.iterparse(source):
        if item.tag == "kanji":
            code = int(item.get("id").split("_")[1], 16)
            if 0x3005 <= code <= 0x9fff or code > 0xffff:
                paths = [stroke(p.get("d")) for p in item.iter("path")]
                characters[chr(code)], curves[chr(code)] = zip(*paths)
            item.clear()

variants = {}
with zipfile.ZipFile(root / "target/kanjivg-20260714-all.zip") as archive:
    for name in sorted(archive.namelist()):
        code, sep, label = Path(name).stem.partition("-")
        if not sep or not name.startswith("kanji/") or not name.endswith(".svg"):
            continue
        ch = chr(int(code, 16))
        if ch in curves:
            svg = ET.fromstring(archive.read(name))
            paths = [stroke(p.get("d"))[1] for p in svg.iter("{http://www.w3.org/2000/svg}path")]
            assert paths, name
            variants.setdefault(ch, {})[label] = paths

for name, data in [("handwriting", characters), ("stroke-curves", curves),
                   ("stroke-variants", variants)]:
    payload = json.dumps(data, ensure_ascii=False, separators=(",", ":")).encode()
    output = root / f"assets/{name}.json.gz"
    if not output.exists() or gzip.decompress(output.read_bytes()) != payload:
        output.write_bytes(gzip.compress(payload, mtime=0))
print(f"{len(characters)} characters, {sum(map(len, variants.values()))} variants for {len(variants)} characters")
