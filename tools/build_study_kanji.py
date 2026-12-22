"""Extract just the KANJIDIC2 fields used for standalone exercises."""
import gzip
import json
import struct
import zlib
from pathlib import Path

assets = Path(__file__).resolve().parents[1] / "assets"
characters = {}
with (assets / "reference.bin").open("rb") as stream:
    offsets = struct.unpack("<1025I", stream.read(4100))
    for start, end in zip(offsets, offsets[1:]):
        for row in zlib.decompress(stream.read(end - start)).splitlines():
            if not row.startswith(b":"):
                continue
            key, data = row.decode().split("\t", 1)
            if len(key) == 2:
                entry = json.loads(data)
                characters[key[1]] = {
                    k: entry[k] for k in ("meanings", "on", "kun", "strokes", "radical")
                }

payload = json.dumps(characters, ensure_ascii=False, sort_keys=True, separators=(",", ":"))
(assets / "study-kanji.json.gz").write_bytes(gzip.compress(payload.encode(), mtime=0))
print(f"{len(characters)} kanji")
