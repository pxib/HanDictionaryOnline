"""Build the local reference from jmdict-simplified JSON release archives.

Run at the repository root with the two ZIPs described in assets/SOURCES.md.
The generated reference.bin is an optional runtime dictionary file.
"""
from collections import defaultdict
from pathlib import Path
import bz2
import json
import struct
import zipfile
import zlib

def lines(name):
    with zipfile.ZipFile("target/" + name + ".zip") as archive:
        with archive.open(archive.namelist()[0]) as stream:
            yield from stream

def encode(value):
    return json.dumps(value, ensure_ascii=False, separators=(",", ":")).encode()

# Independent compressed buckets keep opening a page cheap without building
# a full in-memory dictionary. The first column is the exact Japanese key.
buckets = [bytearray() for _ in range(1024)]

def add(key, value):
    bucket = sum((i + 1) * b for i, b in enumerate(key.encode())) % len(buckets)
    buckets[bucket].extend(key.encode() + b"\t" + encode(value) + b"\n")

def unique(values):
    return list(dict.fromkeys(values))

kanji = {}
for raw in lines("kanjidic2-en"):
    if not raw.startswith(b'{"literal"'):
        continue
    k = json.loads(raw.rstrip(b",]\n\r"))
    groups = (k["readingMeaning"] or {}).get("groups", [])
    def readings(kind):
        return unique(r["value"] for group in groups for r in group["readings"] if r["type"] == kind)
    radical = next((r["value"] for r in k["radicals"] if r["type"] == "classical"), None)
    kanji[k["literal"]] = dict(
        strokes=k["misc"]["strokeCounts"][0], radical=radical,
        on=readings("ja_on"), kun=readings("ja_kun"),
        meanings=unique(m["value"] for g in groups for m in g["meanings"] if m["lang"] == "en"),
    )

def applies(allowed, spelling):
    return "*" in allowed or spelling in allowed

def labels(codes):
    return [tags.get(t, t) for t in codes]

def credits():
    # Keep the original sentence IDs and contributor names, without bundling
    # unrelated text or account details from the full Tatoeba exports.
    wanted = set()
    for raw in lines("jmdict-examples-eng"):
        if b'"sentences":' in raw and raw.startswith(b'{"id"'):
            for sense in json.loads(raw.rstrip(b",]\r\n"))["sense"]:
                for ex in sense["examples"]:
                    wanted.update(s["text"] for s in ex["sentences"])
    owners = {}
    for lang in ("jpn", "eng"):
        with bz2.open("target/" + lang + ".tsv.bz2", "rt", encoding="utf8") as stream:
            for line in stream:
                number, _, sentence, name, *_ = line.split("\t")
                if sentence in wanted:
                    owner = name if name not in ("", "\\N") else "Tatoeba contributors"
                    owners[sentence] = f"#{number} · {owner}"
    return owners

owners = credits()
compounds = defaultdict(list)
by_reading = defaultdict(list)
count = example_count = 0
for raw in lines("jmdict-examples-eng"):
    if raw.startswith(b'"tags":'):
        tags = json.loads(raw.split(b":", 1)[1].rstrip(b",]\r\n"))
    if not raw.startswith(b'{"id"'):
        continue
    entry = json.loads(raw.rstrip(b",]\r\n"))
    spellings = [k for k in entry["kanji"] if "sK" not in k["tags"]]
    kana = [k for k in entry["kana"] if "sk" not in k["tags"]]
    if not kana:
        continue
    senses = []
    for s in entry["sense"]:
        gloss = ", ".join(g["text"] for g in s["gloss"])
        if not gloss:
            continue
        sense = {"meaning":gloss, "pos":s["partOfSpeech"]}
        notes = labels(s["misc"] + s["dialect"] + s["field"]) + s["info"]
        if notes:
            sense["notes"] = notes
        for source, key in [("appliesToKanji","spellings"),("appliesToKana","readings")]:
            if "*" not in s[source]:
                sense[key] = s[source]
        examples = []
        for ex in s["examples"]:
            pair = {a["lang"]: a["text"] for a in ex["sentences"]}
            if pair.get("jpn") in owners and pair.get("eng") in owners:
                credit = owners[pair["jpn"]] + " / " + owners[pair["eng"]]
                examples.append([pair["jpn"], pair["eng"], credit])
        if examples:
            sense["examples"] = examples
            example_count += len(examples)
        senses.append(sense)
    if not senses:
        continue
    forms = []
    for spelling in spellings or [None]:
        for k in kana:
            if spelling and not applies(k["appliesToKanji"], spelling["text"]):
                continue
            term = spelling["text"] if spelling else k["text"]
            forms.append([term, k["text"]])
    if not forms:
        continue
    common = any(k["common"] for k in spellings + kana)
    item = dict(forms=forms, common=common, senses=senses)
    # Include kana aliases for words usually written without their kanji.
    keys = [t for t, r in forms]
    if any("uk" in s["misc"] for s in entry["sense"]):
        keys.extend(k["text"] for k in kana)
    for key in unique(keys):
        add(key, item)
    term, reading = forms[0]
    for written, sound in forms:
        if written != sound:
            by_reading[sound].append((not common, written))
    if len(term) > 1:
        for c in set(term) & kanji.keys():
            compounds[c].append((not common, not term.startswith(c), len(term), term, reading))
    count += 1

for c, info in kanji.items():
    info["words"] = [[t, r] for _, _, _, t, r in sorted(compounds[c])[:10]]
    add(":" + c, info)
for sound, terms in by_reading.items():
    add("@" + sound, unique(t for _, t in sorted(terms))[:10])
add(":pos", tags)

out = Path("assets/reference.bin")
with out.open("wb") as stream:
    stream.seek(4 * (len(buckets) + 1))
    offsets = []
    for bucket in buckets:
        offsets.append(stream.tell())
        stream.write(zlib.compress(bucket, 8))
    offsets.append(stream.tell())
    stream.seek(0)
    stream.write(struct.pack("<%dI" % len(offsets), *offsets))
print(f"{count} entries, {example_count} examples, {len(kanji)} kanji, {out.stat().st_size} bytes")
