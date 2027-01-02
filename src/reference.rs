//! Offline supplementary dictionary. See tools/build_reference.py for the file format.
use crate::conjugation::{self, Class, advanced};
use crate::data::{self, InflectionMatch, Word};
use crate::dictionary::normalize;
use crate::kanji::Kanji;
use flate2::read::ZlibDecoder;
use serde::{Deserialize, de::DeserializeOwned};
use std::{
    collections::HashMap,
    fs::File,
    io::{Read, Seek, SeekFrom},
    path::Path,
    sync::{Arc, LazyLock, Mutex, OnceLock},
};
use wana_kana::ConvertJapanese;

const BUCKETS: usize = 1024;
const HEADER_SIZE: usize = 4 * (BUCKETS + 1);
const BUCKET_CACHE_CAP: usize = 64;

struct Index {
    file: Mutex<File>,
    offsets: [u32; BUCKETS + 1],
    keys: Vec<OnceLock<Box<[u32]>>>,
    cache: Mutex<Vec<(usize, Arc<str>)>>,
}

impl Index {
    fn open(path: &Path) -> Option<Self> {
        let mut file = File::open(path).ok()?;
        let length = file.metadata().ok()?.len();
        let mut header = [0; HEADER_SIZE];
        file.read_exact(&mut header).ok()?;
        let mut offsets = [0; BUCKETS + 1];
        for (offset, bytes) in offsets.iter_mut().zip(header.as_chunks::<4>().0) {
            *offset = u32::from_le_bytes(*bytes);
        }
        if offsets[0] as usize != HEADER_SIZE
            || u64::from(offsets[BUCKETS]) != length
            || offsets.windows(2).any(|pair| pair[0] >= pair[1])
        {
            return None;
        }
        Some(Self {
            file: Mutex::new(file),
            offsets,
            keys: (0..BUCKETS).map(|_| OnceLock::new()).collect(),
            cache: Mutex::new(Vec::with_capacity(BUCKET_CACHE_CAP)),
        })
    }

    fn read_bucket(&self, bucket: usize) -> Option<String> {
        let mut file = self.file.lock().ok()?;
        let start = self.offsets[bucket];
        let end = self.offsets[bucket + 1];
        file.seek(SeekFrom::Start(u64::from(start))).ok()?;
        let mut raw = String::new();
        ZlibDecoder::new((&mut *file).take(u64::from(end - start)))
            .read_to_string(&mut raw)
            .ok()?;
        Some(raw)
    }

    fn bucket(&self, bucket: usize) -> Option<Arc<str>> {
        if let Ok(mut cache) = self.cache.lock()
            && let Some(pos) = cache.iter().position(|(id, _)| *id == bucket)
        {
            let entry = cache.remove(pos);
            let data = Arc::clone(&entry.1);
            cache.push(entry);
            return Some(data);
        }
        let data: Arc<str> = Arc::from(self.read_bucket(bucket)?);
        if let Ok(mut cache) = self.cache.lock() {
            if let Some(pos) = cache.iter().position(|(id, _)| *id == bucket) {
                cache.remove(pos);
            } else if cache.len() >= BUCKET_CACHE_CAP {
                cache.remove(0);
            }
            cache.push((bucket, Arc::clone(&data)));
        }
        Some(data)
    }

    // Most spans and possible verb stems in a sentence are absent. Remember
    // compact fingerprints on the first read instead of repeatedly inflating
    // a whole bucket for misses. Hits still require an exact key comparison.
    fn bucket_for(&self, bucket: usize, key: &str) -> Option<Arc<str>> {
        fn fingerprint(key: &str) -> u32 {
            use std::hash::{DefaultHasher, Hash, Hasher};
            let mut hash = DefaultHasher::new();
            key.hash(&mut hash);
            hash.finish() as u32
        }
        let keys = &self.keys[bucket];
        if let Some(index) = keys.get() {
            index.binary_search(&fingerprint(key)).ok()?;
            return self.bucket(bucket);
        }
        let raw = self.bucket(bucket)?;
        keys.get_or_init(|| {
            let mut index: Vec<_> = raw
                .lines()
                .filter_map(|line| line.split_once('\t'))
                .map(|(key, _)| fingerprint(key))
                .collect();
            index.sort_unstable();
            index.dedup();
            index.into_boxed_slice()
        });
        Some(raw)
    }
}

static INDEX: LazyLock<Option<Index>> = LazyLock::new(|| {
    let executable = std::env::current_exe().ok();
    let directory = executable.as_deref().and_then(Path::parent);
    directory
        .and_then(|dir| Index::open(&dir.join("reference.bin")))
        .or_else(|| directory.and_then(|dir| Index::open(&dir.join("assets/reference.bin"))))
        .or_else(|| Index::open(Path::new("reference.bin")))
        .or_else(|| Index::open(Path::new("assets/reference.bin")))
});

pub fn available() -> bool {
    INDEX.is_some()
}

/// The dictionary is indexed by headword. Read its examples once, on the
/// sentence search worker, skipping duplicate entries for other spellings.
pub fn example_pairs() -> &'static [[String; 3]] {
    static PAIRS: LazyLock<Vec<[String; 3]>> = LazyLock::new(|| {
        let mut pairs = Vec::new();
        let Some(index) = INDEX.as_ref() else {
            return pairs;
        };
        for bucket in 0..BUCKETS {
            let Some(raw) = index.read_bucket(bucket) else {
                continue;
            };
            for line in raw.lines().filter(|s| s.contains("\"examples\"")) {
                if let Some((key, json)) = line.split_once('\t')
                    && let Ok(entry) = serde_json::from_str::<Entry>(json)
                    && entry.forms.first().is_some_and(|form| form[0] == key)
                {
                    pairs.extend(entry.senses.into_iter().flat_map(|sense| sense.examples));
                }
            }
        }
        pairs
    });
    &PAIRS
}
static TAGS: LazyLock<HashMap<String, String>> =
    LazyLock::new(|| records(":pos").pop().unwrap_or_default());

fn records<T: DeserializeOwned>(key: &str) -> Vec<T> {
    let bucket = key
        .bytes()
        .enumerate()
        .map(|(i, b)| (i + 1) * b as usize)
        .sum::<usize>()
        % BUCKETS;
    let Some(raw) = INDEX.as_ref().and_then(|index| index.bucket_for(bucket, key)) else {
        return Vec::new();
    };
    raw.lines()
        .filter_map(|line| line.strip_prefix(key)?.strip_prefix('\t'))
        .filter_map(|value| serde_json::from_str(value).ok())
        .collect()
}

#[derive(Clone, Deserialize, Default)]
#[serde(default)]
pub struct Sense {
    pub meaning: String,
    pos: Vec<String>,
    pub notes: Vec<String>,
    pub examples: Vec<[String; 3]>,
    spellings: Vec<String>,
    readings: Vec<String>,
}
impl Sense {
    pub fn kind(&self) -> String {
        self.pos
            .iter()
            .map(|code| match code.as_str() {
                "n" => "Noun",
                "v1" => "Ichidan verb",
                "vt" => "Transitive",
                "vi" => "Intransitive",
                "vs" => "Suru verb",
                "adj-i" => "I-adjective",
                "adj-na" => "Na-adjective",
                "adv" => "Adverb",
                "exp" => "Expression",
                "int" => "Interjection",
                s if s.starts_with("v5") => "Godan verb",
                _ => TAGS.get(code).map_or(code.as_str(), String::as_str),
            })
            .collect::<Vec<_>>()
            .join("  ·  ")
    }
}

#[derive(Deserialize, Default)]
pub struct Entry {
    pub forms: Vec<[String; 2]>,
    pub common: bool,
    pub senses: Vec<Sense>,
}
impl Entry {
    fn matches(&self, term: &str, sound: &str) -> bool {
        self.forms
            .iter()
            .any(|[t, r]| (t == term || term == r) && (sound.is_empty() || r == sound))
    }
    fn restrict(&mut self, term: &str, reading: &str) {
        self.senses.retain(|s| {
            (s.spellings.is_empty() || s.spellings.iter().any(|t| t == term))
                && (s.readings.is_empty() || s.readings.iter().any(|r| r == reading))
        });
    }
    fn classes(&self, spelling: &str) -> u64 {
        let spelling = normalize(spelling);
        self.senses
            .iter()
            .flat_map(|s| &s.pos)
            .fold(0, |classes, tag| {
                classes
                    | Class::from_tag(tag, &spelling).map_or(0, Class::bit)
                    | advanced::class_from_tag(tag, &spelling).map_or(0, Class::bit)
            })
    }
    fn transitive(&self) -> bool {
        self.senses
            .iter()
            .any(|s| s.pos.iter().any(|tag| tag == "vt"))
    }
    pub fn as_word(&self, t: &str, r: &str) -> Option<Word> {
        Some(Word {
            term: t.into(),
            reading: r.into(),
            kind: self.senses.first()?.kind(),
            meanings: self.senses.iter().map(|s| s.meaning.clone()).collect(),
            common: self.common,
            pos: self
                .senses
                .iter()
                .flat_map(|s| s.pos.iter().cloned())
                .collect(),
            jlpt: String::new(),
            inflection: None,
        })
    }
}

pub(crate) fn find(term: &str, reading: &str, meaning: &str) -> Option<Entry> {
    let mut entries = records::<Entry>(term);
    entries.retain(|e| e.matches(term, reading));
    // Do not infer a reading for a handwritten flashcard with ambiguous kanji.
    if reading.is_empty()
        && (entries.len() != 1
            || entries[0]
                .forms
                .iter()
                .any(|p| p[1] != entries[0].forms[0][1]))
    {
        return None;
    }
    let mut entry = entries.into_iter().max_by_key(|e| {
        (
            e.senses
                .iter()
                .any(|s| s.meaning.eq_ignore_ascii_case(meaning)),
            e.common,
        )
    })?;
    let r = if reading.is_empty() {
        entry.forms.first()?.get(1)?.clone()
    } else {
        reading.to_owned()
    };
    entry.restrict(term, &r);
    Some(entry)
}

pub(crate) use crate::romaji::{is_common_particle, particle_romaji};

pub(crate) fn is_decimal_digit(ch: char) -> bool {
    ch.is_ascii_digit() || ('０'..='９').contains(&ch)
}

pub(crate) fn is_polite_thanks_kanji(s: &str) -> bool {
    matches!(s, "有難う御座いました" | "ありがとう御座いました")
}

/// Find readable lexical boundaries using matching written forms and readings.
/// Full dictionary entries compete with shorter words, so a dictionary entry
/// for an entire compound does not prevent meaningful internal boundaries.
pub fn segmented_romaji(term: &str, reading: &str) -> String {
    use wana_kana::IsJapaneseChar;

    // The final は in these fixed greetings retains its particle pronunciation.
    match (term, reading) {
        ("こんにちは" | "今日は", "こんにちは") | ("こんにちは", "") => {
            return "konnichiwa".into();
        }
        ("こんばんは" | "今晩は", "こんばんは") | ("こんばんは", "") => {
            return "konbanwa".into();
        }
        ("かどうか", "かどうか") => return "ka dou ka".into(),
        ("三日三晩", "みっかみばん") => return "mikka miban".into(),
        ("ばかりか", "ばかりか") => return "bakari ka".into(),
        ("どころか", "どころか") => return "dokoro ka".into(),
        ("には", "には") => return "ni wa".into(),
        ("では", "では") => return "de wa".into(),
        ("とは", "とは") => return "to wa".into(),
        ("へは", "へは") => return "e wa".into(),
        _ => {}
    }

    let reading = if reading.is_empty() {
        if !term.is_empty()
            && term
                .chars()
                .all(|c| c.is_kana() || c == 'ー' || c.is_whitespace() || c == '・')
        {
            term
        } else {
            return String::new();
        }
    } else {
        reading
    };

    let chunks: Vec<_> = reading
        .split(|c: char| c.is_whitespace() || c == '・')
        .filter(|s| !s.is_empty())
        .collect();
    if chunks.len() > 1 {
        let term_chunks: Vec<_> = term
            .split(|c: char| c.is_whitespace() || c == '・')
            .filter(|s| !s.is_empty())
            .collect();
        if term_chunks.len() == chunks.len() {
            return term_chunks
                .iter()
                .zip(chunks.iter())
                .enumerate()
                .map(|(i, (&t, &r))| {
                    if i > 0
                        && t == r
                        && t.chars().count() == 1
                        && let Some(p) = t.chars().next().and_then(particle_romaji)
                    {
                        p.to_owned()
                    } else {
                        segmented_romaji(t, r)
                    }
                })
                .collect::<Vec<_>>()
                .join(" ");
        }
        return chunks
            .iter()
            .enumerate()
            .map(|(i, &chunk)| {
                if i > 0 && chunk == "を" {
                    "o".to_owned()
                } else {
                    segmented_romaji(chunk, chunk)
                }
            })
            .collect::<Vec<_>>()
            .join(" ");
    }

    let cleaned_term;
    let term = if term.contains('・') {
        cleaned_term = term.replace('・', "");
        cleaned_term.as_str()
    } else {
        term
    };

    let count = term.chars().count();
    if !available()
        || !(2..=48).contains(&count)
        || !term.chars().all(|c| c.is_japanese() || c == 'ー')
    {
        return crate::romaji::kana_to_romaji(reading);
    }
    let reading_hira = reading.to_hiragana();
    // Polite greetings can mix kanji and kana across the word boundary.
    if matches!(
        reading_hira.as_str(),
        "ありがとうございます" | "ありがとうございました"
    ) {
        let (thanks, ending) = reading_hira.split_at("ありがとう".len());
        return format!(
            "{} {}",
            crate::romaji::kana_to_romaji(thanks),
            crate::romaji::kana_to_romaji(ending)
        );
    }
    if let Some(stem_term) = term.strip_suffix("でした")
        && let Some(stem_reading) = reading_hira.strip_suffix("でした")
        && stem_term.ends_with("ません")
        && stem_reading.ends_with("ません")
        && stem_term.len() > "ません".len()
    {
        return format!("{} deshita", segmented_romaji(stem_term, stem_reading));
    }
    // A katakana loanword can be part of a longer dictionary headword.
    // Verify both readings before splitting at the change of script.
    if term.starts_with(|c: char| c.is_kanji())
        && let Some(index) = term.find(|c: char| c.is_katakana())
        && let (base, loan) = term.split_at(index)
        && loan.chars().all(|c| c.is_katakana() || c == 'ー')
        && let Some(sound) = reading_hira.strip_suffix(&loan.to_hiragana())
        && local_matches(base)
            .iter()
            .any(|word| word.reading.to_hiragana() == sound)
    {
        return format!(
            "{} {}",
            segmented_romaji(base, sound),
            segmented_romaji(loan, loan)
        );
    }
    if term.starts_with(|c: char| c.is_katakana())
        && let Some(index) = term.find(|c: char| c.is_kanji())
        && let (base, tail) = term.split_at(index)
        && base.chars().count() >= 2
        && base.chars().all(|c| c.is_katakana() || c == 'ー')
        && let Some(sound_tail) = reading_hira.strip_prefix(&base.to_hiragana())
        && local_matches(tail)
            .iter()
            .any(|word| word.reading.to_hiragana() == sound_tail)
    {
        return format!(
            "{} {}",
            segmented_romaji(base, base),
            segmented_romaji(tail, sound_tail)
        );
    }
    for tail in ["ある", "あった", "あります", "ありました"] {
        if let Some(prefix) = term.strip_suffix(&format!("つつ{tail}"))
            && let Some(sound) = reading_hira.strip_suffix(&format!("つつ{tail}"))
        {
            return if prefix.is_empty() {
                format!("tsutsu {}", crate::romaji::kana_to_romaji(tail))
            } else {
                format!(
                    "{} tsutsu {}",
                    segmented_romaji(prefix, sound),
                    crate::romaji::kana_to_romaji(tail)
                )
            };
        }
    }
    // These constructions can be linked as one entry even when する is inflected.
    for (kana, kanji, roman) in [("ように", "様に", "you"), ("ことに", "事に", "koto")] {
        if let Some((base, verb)) = term.rsplit_once(kana).or_else(|| term.rsplit_once(kanji))
            && let Some((sound, ending)) = reading_hira.rsplit_once(kana)
            && ending == verb
            && conjugation::forms("する", Class::Suru.bit())
                .iter()
                .any(|form| form.variants.iter().any(|variant| variant == verb))
        {
            let mut parts = Vec::new();
            if !base.is_empty() {
                parts.push(segmented_romaji(base, sound));
            }
            parts.push(format!(
                "{roman} ni {}",
                crate::romaji::kana_form_romaji(verb)
            ));
            return parts.join(" ");
        }
    }
    // Keep the object particle audible even when the inflected verb is
    // written entirely in kana and has no standalone dictionary entry.
    if let Some((object, verb)) = term.split_once('を')
        && !verb.is_empty()
        && let Some((noun, sound)) = reading_hira.split_once('を')
        && local_matches(object)
            .iter()
            .any(|word| word.reading.to_hiragana() == noun)
    {
        return format!(
            "{} o {}",
            segmented_romaji(object, noun),
            segmented_romaji(verb, sound)
        );
    }
    // Expressions beginning with a written particle before a kanji verb
    // (に対する, に関する, による in kanji) also occur as headwords.
    let mut chars = term.chars();
    if let Some(particle) = chars.next()
        && matches!(
            particle,
            'に' | 'を' | 'が' | 'は' | 'へ' | 'と' | 'で' | 'の' | 'も'
        )
        && chars.as_str().starts_with(|c: char| c.is_kanji())
        && let Some(rest) = reading_hira.strip_prefix(particle)
        && (records::<Entry>(term).iter().any(|entry| {
            entry
                .forms
                .iter()
                .any(|[written, sound]| written == term && sound.to_hiragana() == reading_hira)
                && entry.senses.iter().any(|sense| {
                    sense
                        .pos
                        .iter()
                        .any(|pos| matches!(pos.as_str(), "exp" | "prt"))
                })
        }) || sentence_exact(chars.as_str(), "", "", "").is_some_and(|word| {
            word.reading.to_hiragana() == rest && word.pos.iter().any(|pos| pos.starts_with('v'))
        }))
    {
        let roman = particle_romaji(particle)
            .map_or_else(|| crate::romaji::kana_to_romaji(&particle.to_string()), str::to_owned);
        return format!("{roman} {}", segmented_romaji(chars.as_str(), rest));
    }
    let mut segmenter = RomajiSegmenter::default();
    segmenter
        .split(term, &reading_hira, true)
        .map_or_else(
            || crate::romaji::kana_to_romaji(reading),
            |(_, mut words)| {
                words.reverse();
                words.join(" ")
            },
        )
}

#[derive(Clone)]
struct RomajiCandidate {
    reading: String,
    cost: usize,
    roman: Option<String>,
}

type Segmentation = (usize, Vec<String>);

#[derive(Default)]
struct RomajiSegmenter<'a> {
    candidates: HashMap<&'a str, Vec<RomajiCandidate>>,
    memo: HashMap<(usize, usize), Option<Segmentation>>,
}

impl<'a> RomajiSegmenter<'a> {
    fn lexical_candidates(term: &str, whole: bool) -> Vec<RomajiCandidate> {
        use wana_kana::IsJapaneseChar;
        let length = term.chars().count();
        let kanji = term.chars().filter(|c| c.is_kanji() || *c == '々').count();
        let katakana = term
            .chars()
            .filter(|c| c.is_katakana() || *c == 'ー')
            .count();
        if length == 1 && kanji == 0 {
            return vec![];
        }
        let is_affix_or_func = |p: &String| {
            matches!(
                p.as_str(),
                "pref"
                    | "suf"
                    | "n-pref"
                    | "n-suf"
                    | "prt"
                    | "ctr"
                    | "aux"
                    | "aux-v"
                    | "aux-adj"
            )
        };
        let mut candidates = Vec::new();
        for entry in records::<Entry>(term) {
            // Rare all-kana homographs are weak evidence of a lexical boundary.
            if !entry.common && kanji == 0 && !whole {
                continue;
            }
            for [written, reading] in &entry.forms {
                if written != term && reading != term {
                    continue;
                }
                let cost = entry
                    .senses
                    .iter()
                    .filter(|sense| {
                        (sense.spellings.is_empty() || sense.spellings.contains(written))
                            && (sense.readings.is_empty() || sense.readings.contains(reading))
                            && if length == 1 {
                                !sense.pos.iter().any(is_affix_or_func)
                            } else {
                                sense.pos.is_empty() || !sense.pos.iter().all(is_affix_or_func)
                            }
                    })
                    .map(|sense| {
                        let expression = sense
                            .pos
                            .iter()
                            .any(|p| p == "exp" || (p == "int" && length > 5));
                        let fixed_word = sense.pos.iter().any(|p| {
                            p == "adv"
                                || p == "adj-na"
                                || p == "adj-i"
                                || p == "v1"
                                || p.starts_with("v5")
                        });
                        // A new token has a cost, especially a single kanji. Two- and
                        // three-kanji words, inflected words and mixed-script stems
                        // stay cohesive, while long noun compounds become cheaper
                        // to read as independent lexical units.
                        let compound = if fixed_word {
                            0
                        } else {
                            (kanji.saturating_sub(2) * 4).max(
                                if (kanji == 0 && katakana >= 7) || (kanji > 0 && katakana >= 2) {
                                    6
                                } else {
                                    0
                                },
                            )
                        };
                        5 + usize::from(!entry.common && kanji > 0) * 2
                            + usize::from(length == 1) * 2
                            + usize::from(!whole && kanji == 0 && length <= 2 && katakana == length)
                                * 2
                            + if expression { 10 } else { compound }
                    })
                    .min();
                if let Some(cost) = cost {
                    let roman = reading
                        .chars()
                        .any(|c| c.is_katakana())
                        .then(|| crate::romaji::kana_to_romaji(reading));
                    candidates.push(RomajiCandidate {
                        reading: reading.to_hiragana(),
                        cost,
                        roman,
                    });
                }
            }
        }
        // Inflected verbs and adjectives are often absent as standalone
        // dictionary entries. Use the same verified forms as dictionary search.
        if length >= 2 && term.ends_with(|c: char| c.is_kana()) {
            for word in deinflected_matches(term)
                .into_iter()
                .filter(|word| word.common)
            {
                let Some(reading) = conjugated_reading(term, &word) else {
                    continue;
                };
                let reading = reading.to_hiragana();
                let roman = if word.classes(&word.term) & Class::SuruNoun.bit() != 0 {
                    let root = word.reading.to_hiragana();
                    reading
                        .strip_prefix(&root)
                        .filter(|tail| !tail.is_empty())
                        .map(|tail| {
                            format!(
                                "{} {}",
                                crate::romaji::kana_to_romaji(&root),
                                crate::romaji::kana_to_romaji(tail)
                            )
                        })
                } else {
                    None
                };
                candidates.push(RomajiCandidate {
                    reading,
                    // Inflected expressions with an internal particle should
                    // still compete with their constituent words.
                    cost: if word.term.char_indices().any(|(index, c)| {
                        matches!(c, 'が' | 'を' | 'に' | 'は' | 'と' | 'で' | 'の' | 'へ')
                            && word.term[..index].chars().any(|c| c.is_kanji())
                            && word.term[index + c.len_utf8()..]
                                .chars()
                                .any(|c| c.is_kanji())
                    }) {
                        16
                    } else {
                        5
                    },
                    roman,
                });
            }
        }
        candidates
    }

    fn split(&mut self, term: &'a str, sound: &str, first: bool) -> Option<Segmentation> {
        if term.is_empty() {
            return sound.is_empty().then(|| (0, vec![]));
        }
        if sound.is_empty() {
            return None;
        }
        let key = (term.len(), sound.len());
        if let Some(previous) = self.memo.get(&key) {
            return previous.clone();
        }
        let ends = term
            .char_indices()
            .skip(1)
            .map(|(i, _)| i)
            .chain(std::iter::once(term.len()));
        let mut best: Option<Segmentation> = None;
        for end in ends.collect::<Vec<_>>().into_iter().rev() {
            let prefix = &term[..end];
            let particle = is_common_particle(prefix);
            let mut candidates = self
                .candidates
                .entry(prefix)
                .or_insert_with(|| Self::lexical_candidates(prefix, first && end == term.len()))
                .clone();
            if !first && particle {
                candidates.push(RomajiCandidate {
                    reading: prefix.to_owned(),
                    cost: 1,
                    roman: prefix.chars().next().and_then(particle_romaji).map(str::to_owned),
                });
            }
            if !first
                && matches!(
                    prefix,
                    "です"
                        | "でした"
                        | "でしょう"
                        | "ございます"
                        | "ございました"
                        | "ございません"
                        | "ください"
                        | "ありません"
                        | "だった"
                        | "します"
                        | "しました"
                        | "しません"
                        | "した"
                        | "して"
                        | "しない"
                        | "する"
                )
            {
                candidates.push(RomajiCandidate {
                    reading: prefix.to_owned(),
                    cost: 3,
                    roman: None,
                });
            }
            for candidate in candidates {
                let Some(rest) = sound.strip_prefix(&candidate.reading) else {
                    continue;
                };
                if best
                    .as_ref()
                    .is_some_and(|(cost, _)| *cost <= candidate.cost)
                {
                    continue;
                }
                let Some((tail_cost, mut tail)) = self.split(&term[end..], rest, false) else {
                    continue;
                };
                let total = candidate.cost + tail_cost;
                if best
                    .as_ref()
                    .is_some_and(|(cost, words)| (total, tail.len() + 1) >= (*cost, words.len()))
                {
                    continue;
                }
                let roman = candidate
                    .roman
                    .unwrap_or_else(|| crate::romaji::kana_to_romaji(&candidate.reading));
                tail.push(roman);
                best = Some((total, tail));
            }
            // No multi-token reading can beat a regular standalone word.
            if end == term.len()
                && best
                    .as_ref()
                    .is_some_and(|(cost, _)| *cost <= if first { 5 } else { 1 })
            {
                break;
            }
        }
        self.memo.insert(key, best.clone());
        best
    }
}

#[test]
fn romaji_lexical_spacing() {
    for (term, reading, expected) in [
        ("食べる", "たべる", "taberu"),
        ("木漏れ日", "こもれび", "komorebi"),
        ("ありがとう", "ありがとう", "arigatou"),
        ("こんにちは", "こんにちは", "konnichiwa"),
        ("こんばんは", "こんばんは", "konbanwa"),
        ("気を付ける", "きをつける", "ki o tsukeru"),
        ("に対する", "にたいする", "ni taisuru"),
        ("に対して", "にたいして", "ni taishite"),
        ("に関する", "にかんする", "ni kansuru"),
        (
            "おはようございます",
            "おはようございます",
            "ohayou gozaimasu",
        ),
        ("勉強する", "べんきょうする", "benkyou suru"),
        (
            "日本語を勉強する",
            "にほんごをべんきょうする",
            "nihongo o benkyou suru",
        ),
        ("アイス・クリーム", "アイス・クリーム", "aisu kuriimu"),
        ("私 は 学生", "わたし は がくせい", "watashi wa gakusei"),
        ("歯 は 白い", "は は しろい", "ha wa shiroi"),
        ("には", "には", "ni wa"),
        ("では", "では", "de wa"),
        ("気を", "きを", "ki o"),
        ("ありがとう", "", "arigatou"),
        ("コロナウイルス", "コロナウイルス", "korona uirusu"),
        (
            "新型コロナウイルス",
            "しんがたコロナウイルス",
            "shingata korona uirusu",
        ),
        ("チョコレート", "チョコレート", "chokoreeto"),
        ("ノートパソコン", "ノートパソコン", "nooto pasokon"),
        ("スポーツ大会", "スポーツたいかい", "supootsu taikai"),
        ("食べませんでした", "たべませんでした", "tabemasen deshita"),
    ] {
        assert_eq!(segmented_romaji(term, reading), expected, "{term}");
    }
}

#[test]
fn romaji_query_variants_resolve_entries() {
    if !available() {
        return;
    }
    for (query, term) in [
        ("tōkyō", "東京"),
        ("ōkii", "大きい"),
        ("shimbun", "新聞"),
        ("konnichiwa", "こんにちは"),
        ("benkyō", "勉強"),
        ("ki o tsukeru", "気を付ける"),
        ("kon'ya", "今夜"),
    ] {
        assert!(
            local_matches(query).iter().any(|w| w.term == term),
            "{query}: {:?}",
            local_matches(query)
        );
    }
}

#[test]
fn romaji_compound_boundaries() {
    for (term, reading, expected) in [
        (
            "立ち入り禁止区域",
            "たちいりきんしくいき",
            "tachiiri kinshi kuiki",
        ),
        (
            "立入禁止区域",
            "たちいりきんしくいき",
            "tachiiri kinshi kuiki",
        ),
        ("立ち入り禁止", "たちいりきんし", "tachiiri kinshi"),
        ("国際空港", "こくさいくうこう", "kokusai kuukou"),
        ("国際連合", "こくさいれんごう", "kokusai rengou"),
        ("東京大学", "とうきょうだいがく", "toukyou daigaku"),
        ("日本語学校", "にほんごがっこう", "nihongo gakkou"),
        ("日常生活", "にちじょうせいかつ", "nichijou seikatsu"),
        ("取り扱い注意", "とりあつかいちゅうい", "toriatsukai chuui"),
        (
            "日本語能力試験",
            "にほんごのうりょくしけん",
            "nihongo nouryoku shiken",
        ),
        ("自動販売機", "じどうはんばいき", "jidou hanbaiki"),
        (
            "取り扱い説明書",
            "とりあつかいせつめいしょ",
            "toriatsukai setsumeisho",
        ),
    ] {
        assert_eq!(segmented_romaji(term, reading), expected, "{term}");
    }
}

#[test]
fn romaji_preserves_lexical_words_and_mixed_expressions() {
    for (term, reading, expected) in [
        ("立ち入り", "たちいり", "tachiiri"),
        ("取り扱い", "とりあつかい", "toriatsukai"),
        ("申し込み", "もうしこみ", "moushikomi"),
        ("読み書き", "よみかき", "yomikaki"),
        ("食べ物", "たべもの", "tabemono"),
        ("お好み焼き", "おこのみやき", "okonomiyaki"),
        ("木漏れ日", "こもれび", "komorebi"),
        ("日本語", "にほんご", "nihongo"),
        ("新幹線", "しんかんせん", "shinkansen"),
        ("一生懸命", "いっしょうけんめい", "isshoukenmei"),
        ("今日", "きょう", "kyou"),
        ("明後日", "あさって", "asatte"),
        ("五月雨", "さみだれ", "samidare"),
        ("大人", "おとな", "otona"),
        ("今日の予定", "きょうのよてい", "kyou no yotei"),
        ("大人料金", "おとなりょうきん", "otona ryoukin"),
        (
            "申し訳ありません",
            "もうしわけありません",
            "moushiwake arimasen",
        ),
        ("お疲れ様です", "おつかれさまです", "otsukaresama desu"),
        ("目を覚ます", "めをさます", "me o samasu"),
        (
            "日本語を勉強する",
            "にほんごをべんきょうする",
            "nihongo o benkyou suru",
        ),
        ("食べました", "たべました", "tabemashita"),
        (
            "魚を食べました",
            "さかなをたべました",
            "sakana o tabemashita",
        ),
        ("学校へ行った", "がっこうへいった", "gakkou e itta"),
        (
            "日本語を勉強しました",
            "にほんごをべんきょうしました",
            "nihongo o benkyou shimashita",
        ),
    ] {
        assert_eq!(segmented_romaji(term, reading), expected, "{term}");
    }
}

/// Include readings beyond the first spelling/reading pair returned by search.
pub(crate) fn readings_for(term: &str) -> impl Iterator<Item = String> + '_ {
    records::<Entry>(term)
        .into_iter()
        .flat_map(|e| e.forms)
        .filter_map(move |[spelling, reading]| (spelling == term).then_some(reading))
}

pub fn local_matches(q: &str) -> Vec<Word> {
    if !available() || q.is_empty() || q.chars().count() > 90 || q.starts_with(['@', ':']) {
        return vec![];
    }
    let mut out = Vec::new();
    for mut entry in records::<Entry>(q) {
        if let Some([_, r]) = entry.forms.iter().find(|[t, r]| t == q || r == q).cloned() {
            entry.restrict(q, &r);
            if let Some(word) = entry.as_word(q, &r) {
                out.push(word);
            }
        }
    }
    let keys: Vec<String> = if crate::romaji::is_romaji_query(q) {
        crate::romaji::parse_query_variants(q)
    } else if !q.chars().any(|c| c.is_ascii_alphabetic()) {
        vec![q.to_owned()]
    } else {
        Vec::new()
    };
    for kana in keys {
        for key in std::iter::once(kana.clone()).chain(
            records::<Vec<String>>(&format!("@{kana}"))
                .into_iter()
                .flatten(),
        ) {
            if key != q
                && let Some(word) = find(&key, &kana, "").and_then(|e| e.as_word(&key, &kana))
                && !out.iter().any(|w| w.same(&word))
            {
                out.push(word);
            }
        }
    }
    out.sort_by_key(|w| (w.term != q, !w.common));
    out
}

mod sentence;
use sentence::sentence_exact;
pub(crate) use sentence::counter_reading;
pub(crate) use sentence::readings;
pub use sentence::sentence_words;

/// Resolve inflected queries against the attested dictionary classes.
pub fn deinflected_matches(query: &str) -> Vec<Word> {
    if !available() {
        return Vec::new();
    }
    let query = crate::dictionary::inflection_surface(query);
    if query.chars().count() < 2
        || query.chars().count() > 90
        || query.chars().any(|c| c.is_ascii_alphabetic())
    {
        return Vec::new();
    }
    let surface = query.as_str();
    let candidates = conjugation::candidates(surface);
    let mut matches = Vec::<(bool, Word)>::new();
    for base in candidates.lookup_terms() {
        let mut keys = vec![base.to_owned()];
        keys.extend(
            records::<Vec<String>>(&format!("@{base}"))
                .into_iter()
                .flatten(),
        );
        let katakana = base.to_katakana();
        if katakana != base {
            keys.push(katakana);
        }
        keys.sort();
        keys.dedup();
        for key in keys {
            for entry in records::<Entry>(&key) {
                for [term, reading] in &entry.forms {
                    if normalize(term) != base && normalize(reading) != base {
                        continue;
                    }
                    // Keep sense restrictions specific to the matched spelling and reading.
                    let mut matching = Entry {
                        forms: Vec::new(),
                        common: entry.common,
                        senses: entry.senses.clone(),
                    };
                    matching.restrict(term, reading);
                    let classes = matching.classes(base);
                    let standard = candidates
                        .by_base
                        .get(base)
                        .is_some_and(|rows| rows.iter().any(|row| row.classes & classes != 0));
                    let analyses =
                        candidates.analyses(base, classes, matching.transitive(), surface);
                    if analyses.is_empty()
                        || normalize(term) == surface
                        || normalize(reading) == surface
                    {
                        continue;
                    }
                    if let Some(mut word) = matching.as_word(term, reading) {
                        word.inflection = Some(InflectionMatch {
                            surface: surface.to_owned(),
                            analyses,
                        });
                        matches.push((standard, word));
                    }
                }
            }
        }
    }
    matches.sort_by(|(a, x), (b, y)| {
        (!a, !x.common, &x.term, &x.reading).cmp(&(!b, !y.common, &y.term, &y.reading))
    });
    let mut out = Vec::<Word>::new();
    for (_, word) in matches {
        if let Some(existing) = out.iter_mut().find(|w| w.same(&word)) {
            existing.merge_inflection(&word);
        } else {
            out.push(word);
        }
    }
    out.truncate(20);
    out
}

/// Pair an inflected spelling with the kana form generated by the same rule.
pub fn conjugated_reading(surface: &str, word: &Word) -> Option<String> {
    let classes = word.classes(&word.term);
    let reading_classes = classes & word.classes(&word.reading);
    let surface = normalize(surface);
    let readings = conjugation::forms(&word.reading, reading_classes);
    if let Some(reading) = readings
        .iter()
        .flat_map(|form| &form.variants)
        .find(|reading| normalize(reading) == surface)
    {
        return Some(reading.clone());
    }
    let basic = conjugation::forms(&word.term, classes)
        .iter()
        .find_map(|form| {
            let index = form
                .variants
                .iter()
                .position(|variant| normalize(variant) == surface)?;
            let read = readings.iter().find(|read| read.label == form.label)?;
            read.variants.get(index).cloned()
        });
    basic
        .or_else(|| {
            conjugation::inflect_reading(
                &word.term,
                &word.reading,
                classes,
                reading_classes,
                &surface,
            )
        })
        .or_else(|| {
        let readings = advanced::forms(&word.reading, reading_classes, word.transitive());
        if let Some(reading) = readings
            .iter()
            .find(|reading| normalize(&reading.spelling) == surface)
        {
            return Some(reading.spelling.clone());
        }
        let forms = advanced::forms(&word.term, classes, word.transitive());
        let form = forms
            .iter()
            .find(|form| normalize(&form.spelling) == surface)?;
        readings
            .into_iter()
            .find(|read| read.number == form.number)
            .map(|read| read.spelling)
    })
}

impl Kanji {
    pub fn related(&self, exclude: &str) -> Vec<Word> {
        self.words
            .iter()
            .filter(|[t, _]| t != exclude)
            .filter_map(|[t, r]| find(t, r, "")?.as_word(t, r))
            .take(5)
            .collect()
    }
}

pub struct Details {
    pub word: Word,
    pub entry: Entry,
    pub kanji: Vec<(char, Kanji)>,
    pub conjugation: Vec<conjugation::ConjugatedForm>,
    pub conjugation_readings: Vec<conjugation::ConjugatedForm>,
    pub advanced_conjugation: Vec<advanced::Form>,
    pub advanced_readings: Vec<advanced::Form>,
}
impl Details {
    pub fn new(word: Word) -> Self {
        let mut entry = find(
            &word.term,
            &word.reading,
            word.meanings.first().map_or("", String::as_str),
        )
        .unwrap_or_default();
        let has_reference_senses = !entry.senses.is_empty();
        if !has_reference_senses {
            entry.senses = word
                .meanings
                .iter()
                .map(|m| Sense {
                    meaning: m.clone(),
                    ..Default::default()
                })
                .collect();
        }
        if let Some((_, ja, en)) = data::featured().into_iter().find(|(w, _, _)| w.same(&word))
            && let Some(sense) = entry.senses.first_mut()
        {
            sense
                .examples
                .insert(0, [ja.into(), en.into(), String::new()]);
        }
        let mut kanji = Vec::new();
        for c in word.term.chars() {
            if !matches!(c,'㐀'..='鿿'|'豈'..='﫿'|'\u{20000}'..='\u{323af}')
                || kanji.iter().any(|(ch, _)| *ch == c)
            {
                continue;
            }
            if let Some(k) = records::<Kanji>(&format!(":{c}"))
                .pop()
                .or_else(|| crate::kanji::kanji(c).cloned())
            {
                kanji.push((c, k));
            }
        }
        let classes_for = |spelling: &str| {
            if has_reference_senses {
                entry.classes(spelling)
            } else {
                word.classes(spelling)
            }
        };
        let classes = classes_for(&word.term);
        let transitive = if has_reference_senses {
            entry.transitive()
        } else {
            word.transitive()
        };
        let conjugation = conjugation::forms(&word.term, classes);
        let advanced_conjugation = advanced::forms(&word.term, classes, transitive);
        let reading = if word.reading.is_empty() {
            entry
                .forms
                .iter()
                .find(|[term, _]| term == &word.term)
                .map_or("", |[_, reading]| reading.as_str())
        } else {
            &word.reading
        };
        let reading_classes = if reading == word.term || reading.is_empty() {
            0
        } else {
            classes & classes_for(reading)
        };
        let conjugation_readings = conjugation::forms(reading, reading_classes);
        let advanced_readings = advanced::forms(reading, reading_classes, transitive);
        Self {
            word,
            entry,
            kanji,
            conjugation,
            conjugation_readings,
            advanced_conjugation,
            advanced_readings,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sentence_links_resolve_words_and_inflections() {
        if !available() {
            return;
        }
        let sentence = "猫が魚を食べました。";
        let words = sentence_words(sentence, &crate::morphology::analyze(sentence));
        assert!(
            words
                .iter()
                .any(|(range, word)| *range == (0..1) && word.term == "猫")
        );
        assert!(
            words
                .iter()
                .any(|(range, word)| *range == (1..2) && word.pos.iter().any(|pos| pos == "prt"))
        );
        assert!(
            words
                .iter()
                .any(|(range, word)| *range == (4..9) && word.term == "食べる")
        );
        assert!(words.iter().all(|(range, _)| range.end <= 9));
        let sentence = "ありがとう。また、次の日にくるようにします。";
        let words = sentence_words(sentence, &crate::morphology::analyze(sentence));
        assert!(
            words
                .iter()
                .any(|(_, word)| word.term == "日" && word.reading == "ひ")
        );
        let sentence = "人は学生です。";
        let words = sentence_words(sentence, &crate::morphology::analyze(sentence));
        assert!(
            words
                .iter()
                .any(|(_, word)| word.term == "人" && word.reading == "ひと")
        );
    }

    #[test]
    fn entries_and_inflection() {
        let d = Details::new(Word::new("食べる", "たべる", "eat", "Verb"));
        assert_eq!(d.entry.senses[0].meaning, "to eat");
        assert!(!d.entry.senses[0].examples.is_empty());
        assert_eq!(d.kanji[0].1.strokes, 9);
        assert!(d.kanji[0].1.on.contains(&"ショク".to_owned()));
        for (label, expected) in [
            ("polite", "食べます"),
            ("negative", "食べない"),
            ("past", "食べた"),
            ("te-form", "食べて"),
        ] {
            assert!(
                d.conjugation
                    .iter()
                    .any(|row| row.label == label && row.variants.iter().any(|v| v == expected))
            );
        }
        assert!(
            d.advanced_conjugation
                .iter()
                .any(|row| row.spelling == "食べてる")
        );
        assert!(
            Details::new(Word::new("猫", "ねこ", "cat", "Noun"))
                .conjugation
                .is_empty()
        );
    }
    #[test]
    fn deinflection_matches_dictionary_classes() {
        for (query, base) in [
            ("食べました", "食べる"),
            ("泳いだ", "泳ぐ"),
            ("高くない", "高い"),
            ("食べている", "食べる"),
            ("たべました", "食べる"),
            ("tabemashita", "食べる"),
        ] {
            let words = deinflected_matches(query);
            assert!(words.iter().any(|w| w.term == base), "{query}: {words:?}");
        }
    }
    #[test]
    fn deinflection_preserves_rule_breakdowns() {
        let words = deinflected_matches("待ってる");
        let found = words
            .iter()
            .find(|word| word.term == "待つ")
            .unwrap()
            .inflection
            .as_ref()
            .unwrap();
        assert_eq!(found.analyses.len(), 1, "{found:?}");
        assert_eq!(
            found.analyses[0].chain,
            ["待つ", "待って", "待っている", "待ってる"]
        );
        let words = deinflected_matches("取り戻せなかった");
        let word = words
            .iter()
            .find(|word| word.term == "取り戻す")
            .expect("取り戻す");
        let found = word.inflection.as_ref().unwrap();
        assert_eq!(found.surface, "取り戻せなかった");
        assert!(
            found
                .analyses
                .iter()
                .any(|analysis| analysis.label == "Potential · Negative · Past"
                    && analysis.chain
                        == ["取り戻す", "取り戻せる", "取り戻せない", "取り戻せなかった"]),
            "{found:?}"
        );
        let words = deinflected_matches("食べられなかった");
        let found = words
            .iter()
            .find(|word| word.term == "食べる")
            .unwrap()
            .inflection
            .as_ref()
            .unwrap();
        for label in ["Potential · Negative · Past", "Passive · Negative · Past"] {
            assert!(
                found
                    .analyses
                    .iter()
                    .any(|analysis| analysis.label == label),
                "{found:?}"
            );
        }
        let words = deinflected_matches("読んじゃった");
        let found = words
            .iter()
            .find(|word| word.term == "読む")
            .unwrap()
            .inflection
            .as_ref()
            .unwrap();
        assert!(
            found
                .analyses
                .iter()
                .any(|analysis| analysis.chain.iter().any(|form| form == "読んでしまった")),
            "{found:?}"
        );
        let words = deinflected_matches("食べている");
        let found = words
            .iter()
            .find(|word| word.term == "食べる")
            .unwrap()
            .inflection
            .as_ref()
            .unwrap();
        assert!(
            found
                .analyses
                .iter()
                .any(|analysis| analysis.chain == ["食べる", "食べて", "食べている"]),
            "{found:?}"
        );
        assert!(
            local_matches("取り戻す")
                .iter()
                .all(|word| word.inflection.is_none())
        );
    }
    #[test]
    fn exact_reading_and_custom_fallback() {
        let unknown = Details::new(Word::new("家", "まいほーむ", "My home", ""));
        assert_eq!(unknown.entry.senses[0].meaning, "My home");
        assert!(unknown.entry.forms.is_empty());
        assert_eq!(
            find("水", "みず", "").unwrap().senses[0].meaning,
            "water (esp. cool or cold)"
        );
        assert!(local_matches("taberu").iter().any(|w| w.term == "食べる"));
        let old: Word = serde_json::from_str(
            r#"{"term":"猫","reading":"ねこ","kind":"Noun","meanings":["Cat"]}"#,
        )
        .unwrap();
        assert_eq!(Details::new(old).kanji[0].0, '猫');
    }

    #[test]
    fn bucket_cache_returns_consistent_entries() {
        if !available() {
            return;
        }
        let index = INDEX.as_ref().unwrap();
        let bucket = "食べる"
            .bytes()
            .enumerate()
            .map(|(i, b)| (i + 1) * b as usize)
            .sum::<usize>()
            % BUCKETS;
        let first = index.bucket_for(bucket, "食べる").unwrap();
        let second = index.bucket_for(bucket, "食べる").unwrap();
        assert!(Arc::ptr_eq(&first, &second));
        assert_eq!(local_matches("食べる"), local_matches("食べる"));
    }
}
