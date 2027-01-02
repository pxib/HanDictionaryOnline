//! Embedded character data shared by quizzes and the radical browser.
use serde::Deserialize;
use std::sync::OnceLock;
use wana_kana::ConvertJapanese;

#[derive(Clone, Deserialize)]
pub struct Kanji {
    pub strokes: u8,
    pub radical: Option<u8>,
    pub meanings: Vec<String>,
    pub on: Vec<String>,
    pub kun: Vec<String>,
    #[serde(default)]
    pub(crate) words: Vec<[String; 2]>,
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

/// A Japanese phrase selects its characters in reading order. For readings
/// and English glosses, prefer exact matches over words within a gloss.
pub fn search(query: &str) -> Vec<char> {
    let mut chars = Vec::new();
    for ch in query.chars() {
        if kanji(ch).is_some() && !chars.contains(&ch) {
            chars.push(ch);
        }
    }
    let query = crate::dictionary::normalize(query.trim());
    if !chars.is_empty() || query.is_empty() {
        return chars;
    }
    let kana_variants = if crate::romaji::is_romaji_query(&query) {
        let variants = crate::romaji::parse_query_variants(&query);
        if variants.is_empty() {
            vec![query.to_hiragana()]
        } else {
            variants
        }
    } else {
        vec![query.to_hiragana()]
    };
    let mut matches = Vec::new();
    for row in INDEX {
        let ch = char::from_u32(u32::from_le_bytes(row[..4].try_into().unwrap())).unwrap();
        let k = kanji(ch).unwrap();
        let rank = if k.meanings.iter().any(|s| s.eq_ignore_ascii_case(&query)) {
            0
        } else if k.readings().any(|s| {
            let reading = crate::dictionary::normalize(s.trim_matches('-'));
            kana_variants.iter().any(|kana| {
                reading.replace('.', "") == *kana
                    || reading
                        .split_once('.')
                        .is_some_and(|(stem, _)| stem == *kana)
            })
        }) {
            1
        } else if k
            .meanings
            .iter()
            .any(|s| s.to_ascii_lowercase().contains(&query))
        {
            2
        } else {
            continue;
        };
        matches.push((rank, k.on.is_empty() || k.kun.is_empty(), k.strokes, ch));
    }
    matches.sort_unstable();
    matches.into_iter().map(|(_, _, _, ch)| ch).collect()
}

#[test]
fn direct_search_preserves_order_and_matches_readings_and_glosses() {
    assert_eq!(search("日本の日本語"), ['日', '本', '語']);
    assert_eq!(search("Water")[0], '水');
    for q in ["みず", "ミズ", "mizu", "スイ"] {
        assert!(search(q).contains(&'水'));
    }
    assert!(search("たべる").contains(&'食'));
    assert!(search(" ").is_empty());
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
