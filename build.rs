use flate2::read::GzDecoder;
use std::{collections::BTreeMap, env, fs, io::Read, path::Path};
use wana_kana::{ConvertJapanese, IsJapaneseChar};

#[path = "src/mora.rs"]
mod mora;

fn main() {
    let out = env::var_os("OUT_DIR").unwrap();
    let out = Path::new(&out);
    println!("cargo:rerun-if-changed=src/mora.rs");
    println!("cargo:rerun-if-changed=assets/pitch-accents.tsv.gz");
    println!("cargo:rerun-if-changed=assets/fuji.png");
    println!("cargo:rerun-if-changed=assets/study-kanji.json.gz");
    println!("cargo:rerun-if-changed=assets/handwriting.json.gz");
    println!("cargo:rerun-if-changed=assets/stroke-curves.json.gz");
    build_pitch(out);
    build_kanji(out);
    build_templates(out);
    println!("cargo:rerun-if-changed=assets/stroke-variants.json.gz");
    build_preview_curves(out);

    // Match the full banner's 222 logical pixels at normal and high DPI.
    let art = image::open("assets/fuji.png").unwrap();
    for scale in [1, 2] {
        art.resize(
            666 * scale,
            222 * scale,
            image::imageops::FilterType::Lanczos3,
        )
        .save(out.join(format!("fuji-{scale}.png")))
        .unwrap();
    }
}

fn build_kanji(out: &Path) {
    let source = fs::File::open("assets/study-kanji.json.gz").unwrap();
    let entries: BTreeMap<char, serde_json::Value> =
        serde_json::from_reader(GzDecoder::new(source)).unwrap();
    let mut index = Vec::new();
    let mut data = Vec::new();
    // Bucket by classical radical. Store only the stroke count and a 16-bit
    // reference to the existing code point index, never a second copy of the data.
    let mut radicals = vec![Vec::new(); 214];
    for (i, (ch, value)) in entries.into_iter().enumerate() {
        if let Some(number) = value["radical"].as_u64() {
            let strokes = u8::try_from(value["strokes"].as_u64().unwrap()).unwrap();
            radicals[number as usize - 1].push((strokes, u16::try_from(i).unwrap()));
        }
        index.extend((ch as u32).to_le_bytes());
        index.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
        serde_json::to_writer(&mut data, &value).unwrap();
    }
    fs::write(out.join("kanji.index"), index).unwrap();
    fs::write(out.join("kanji.json"), data).unwrap();
    let mut offsets = vec![0, 0];
    let mut matches = Vec::new();
    for mut group in radicals {
        group.sort_unstable();
        for (strokes, i) in group {
            matches.push(strokes);
            matches.extend(i.to_le_bytes());
        }
        offsets.extend(u16::try_from(matches.len() / 3).unwrap().to_le_bytes());
    }
    fs::write(out.join("radicals.offsets"), offsets).unwrap();
    fs::write(out.join("radicals.index"), matches).unwrap();
}

fn build_templates(out: &Path) {
    let source = fs::File::open("assets/handwriting.json.gz").unwrap();
    let entries: BTreeMap<char, Vec<Vec<[u8; 2]>>> =
        serde_json::from_reader(GzDecoder::new(source)).unwrap();
    let mut data = Vec::new();
    for (ch, strokes) in entries {
        data.extend((ch as u32).to_le_bytes());
        data.push(u8::try_from(strokes.len()).unwrap());
        for stroke in strokes {
            data.push(u8::try_from(stroke.len()).unwrap());
            data.extend(stroke.into_iter().flatten());
        }
    }
    fs::write(out.join("strokes.bin"), data).unwrap();
}

type Curves = Vec<Vec<[i16; 2]>>;

fn encode_curves(data: &mut Vec<u8>, strokes: Curves) {
    assert!(!strokes.is_empty());
    data.push(u8::try_from(strokes.len()).unwrap());
    for stroke in strokes {
        // One initial point followed by two controls and an endpoint per cubic.
        assert!(stroke.len() >= 4 && stroke.len() % 3 == 1);
        data.push(u8::try_from(stroke.len() / 3).unwrap());
        data.extend(stroke.into_iter().flatten().flat_map(i16::to_le_bytes));
    }
}

fn build_preview_curves(out: &Path) {
    let source = fs::File::open("assets/stroke-curves.json.gz").unwrap();
    let entries: BTreeMap<char, Curves> = serde_json::from_reader(GzDecoder::new(source)).unwrap();
    let mut index = Vec::new();
    let mut data = Vec::new();
    for (ch, strokes) in entries {
        index.extend((ch as u32).to_le_bytes());
        index.extend(u32::try_from(data.len()).unwrap().to_le_bytes());
        encode_curves(&mut data, strokes);
    }

    let source = fs::File::open("assets/stroke-variants.json.gz").unwrap();
    let variants: BTreeMap<char, BTreeMap<String, Curves>> =
        serde_json::from_reader(GzDecoder::new(source)).unwrap();
    let mut forms = String::from("&[");
    for (ch, alternatives) in variants {
        for (label, strokes) in alternatives {
            forms.push_str(&format!("({ch:?}, {label:?}, {}),", data.len()));
            encode_curves(&mut data, strokes);
        }
    }
    forms.push_str("]");
    fs::write(out.join("variants.rs"), forms).unwrap();
    fs::write(out.join("curves.index"), index).unwrap();
    fs::write(out.join("curves.bin"), data).unwrap();
}

fn build_pitch(out: &Path) {
    let mut text = String::new();
    GzDecoder::new(fs::File::open("assets/pitch-accents.tsv.gz").unwrap())
        .read_to_string(&mut text)
        .unwrap();
    let mut words = BTreeMap::new();
    let mut readings = BTreeMap::new();
    for line in text.lines() {
        let mut fields = line.split('\t');
        let (Some(term), Some(reading), Some(accents)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Some(accent) = accents.split(',').next().and_then(|n| n.parse::<u8>().ok()) else {
            continue;
        };
        let reading = if reading.is_empty() { term } else { reading }.to_hiragana();
        if !reading.chars().all(|c| c.is_kana()) || usize::from(accent) > mora::mora_count(&reading)
        {
            continue;
        }
        assert!(!term.is_empty() && !term.contains('\0'));
        words.entry((term, reading.clone())).or_insert(accent);
        readings
            .entry(reading)
            .and_modify(|previous| {
                if *previous != Some(accent) {
                    *previous = None;
                }
            })
            .or_insert(Some(accent));
    }
    // An empty term marks a kana fallback. Only unambiguous readings qualify.
    for (reading, accent) in readings {
        if let Some(accent) = accent {
            words.insert(("", reading), accent);
        }
    }

    // Sorted records: accent byte, UTF-8 term, NUL, UTF-8 reading.
    // A final sentinel offset gives the length of the last record.
    let mut offsets = Vec::new();
    let mut records = Vec::new();
    for ((term, reading), accent) in words {
        offsets.extend(u32::try_from(records.len()).unwrap().to_le_bytes());
        records.push(accent);
        records.extend(term.as_bytes());
        records.push(0);
        records.extend(reading.as_bytes());
    }
    offsets.extend(u32::try_from(records.len()).unwrap().to_le_bytes());
    fs::write(out.join("pitch.offsets"), offsets).unwrap();
    fs::write(out.join("pitch.records"), records).unwrap();
}
