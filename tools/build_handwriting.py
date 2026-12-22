"""Convert KanjiVG (Ulrich Apel, CC BY-SA 3.0, https://kanjivg.tagaini.net/)
to compact polylines. See assets/SOURCES.md for the source release.
"""
import gzip
import json
import re
import xml.etree.ElementTree as ET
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
    while tokens:
        if tokens[0].isalpha():
            command = tokens.pop(0)
            assert command in ("C", "c", "S", "s")
        offset = start if command.islower() else 0
        first = 2*start-control if command.lower() == "s" else offset+pair()
        control, end = offset+pair(), offset+pair()
        flatten(start, first, control, end, points)
        start = end
    return [[round(p.real), round(p.imag)] for p in points]


characters = {}
with gzip.open(root / "target/kanjivg-20260714.xml.gz") as source:
    for _, item in ET.iterparse(source):
        if item.tag == "kanji":
            code = int(item.get("id").split("_")[1], 16)
            if 0x3005 <= code <= 0x9fff or code > 0xffff:
                characters[chr(code)] = [stroke(p.get("d")) for p in item.iter("path")]
            item.clear()

payload = json.dumps(characters, ensure_ascii=False, separators=(",", ":")).encode()
(root / "assets/handwriting.json.gz").write_bytes(gzip.compress(payload, mtime=0))
print(f"{len(characters)} characters")
