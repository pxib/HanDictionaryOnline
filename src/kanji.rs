//! Embedded character data shared by quizzes and the radical browser.
use serde::Deserialize;
use std::sync::OnceLock;

#[derive(Deserialize)]
pub struct Kanji {
    pub strokes: u8,
    pub radical: Option<u8>,
    pub meanings: Vec<String>,
    pub on: Vec<String>,
    pub kun: Vec<String>,
}

// Search by code point and decode only characters actually used for study.
const INDEX: &[[u8; 8]] = include_bytes!(concat!(env!("OUT_DIR"), "/kanji.index"))
    .as_chunks::<8>()
    .0;
const DATA: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/kanji.json"));
static KANJI: [OnceLock<Kanji>; INDEX.len()] = [const { OnceLock::new() }; INDEX.len()];

pub fn kanji(ch: char) -> Option<&'static Kanji> {
    let i = INDEX
        .binary_search_by_key(&(ch as u32), |row| {
            u32::from_le_bytes(row[..4].try_into().unwrap())
        })
        .ok()?;
    Some(KANJI[i].get_or_init(|| {
        let offset = |row: &[u8; 8]| u32::from_le_bytes(row[4..].try_into().unwrap()) as usize;
        let start = offset(&INDEX[i]);
        let end = INDEX.get(i + 1).map_or(DATA.len(), offset);
        serde_json::from_slice(&DATA[start..end]).expect("embedded kanji data")
    }))
}

impl Kanji {
    pub fn readings(&self) -> impl Iterator<Item = &String> {
        self.on.iter().chain(&self.kun)
    }

    pub fn gloss(&self) -> String {
        self.meanings
            .iter()
            .take(3)
            .map(String::as_str)
            .collect::<Vec<_>>()
            .join(", ")
    }
}

const OFFSETS: &[u8; 215 * 2] = include_bytes!(concat!(env!("OUT_DIR"), "/radicals.offsets"));
const MATCHES: &[[u8; 3]] = include_bytes!(concat!(env!("OUT_DIR"), "/radicals.index"))
    .as_chunks::<3>()
    .0;

/// Zero-based radical index. Only decode code points in visible rows.
pub fn radical_matches(index: usize) -> &'static [[u8; 3]] {
    let offset = |i: usize| u16::from_le_bytes([OFFSETS[2 * i], OFFSETS[2 * i + 1]]) as usize;
    &MATCHES[offset(index)..offset(index + 1)]
}

pub fn character([_, lo, hi]: [u8; 3]) -> char {
    let row = INDEX[u16::from_le_bytes([lo, hi]) as usize];
    char::from_u32(u32::from_le_bytes(row[..4].try_into().unwrap())).unwrap()
}

#[test]
fn radical_index_covers_the_study_data_in_stroke_order() {
    let mut seen = vec![false; INDEX.len()];
    for i in 0..214 {
        let group = radical_matches(i);
        assert!(!group.is_empty());
        assert!(group.is_sorted_by_key(|row| row[0]));
        for &row @ [strokes, lo, hi] in group {
            let slot = &mut seen[u16::from_le_bytes([lo, hi]) as usize];
            assert!(!*slot);
            *slot = true;
            let k = kanji(character(row)).unwrap();
            assert_eq!(k.radical, Some(i as u8 + 1));
            assert_eq!(k.strokes, strokes);
        }
    }
    assert!(seen.into_iter().all(|s| s));
}
