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
    sync::{LazyLock, Mutex},
};
use wana_kana::ConvertJapanese;

const BUCKETS: usize = 1024;
const HEADER_SIZE: usize = 4 * (BUCKETS + 1);

struct Index {
    file: Mutex<File>,
    offsets: [u32; BUCKETS + 1],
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
        })
    }

    fn bucket(&self, bucket: usize) -> Option<String> {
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
            let Some(raw) = index.bucket(bucket) else {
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
    let Some(raw) = INDEX.as_ref().and_then(|index| index.bucket(bucket)) else {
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
        _ => {}
    }

    let chunks: Vec<_> = reading
        .split(|c: char| c.is_whitespace() || c == '・')
        .filter(|s| !s.is_empty())
        .collect();
    if chunks.len() != 1 {
        return chunks
            .iter()
            .map(|s| s.to_romaji())
            .collect::<Vec<_>>()
            .join(" ");
    }
    let count = term.chars().count();
    if !available() || !(3..=24).contains(&count) || !term.chars().all(|c| c.is_japanese()) {
        return reading.to_romaji();
    }
    // Polite greetings can mix kanji and kana across the word boundary.
    if matches!(reading, "ありがとうございます" | "ありがとうございました") {
        let (thanks, ending) = reading.split_at("ありがとう".len());
        return format!("{} {}", thanks.to_romaji(), ending.to_romaji());
    }
    // A katakana loanword can be part of a longer dictionary headword.
    // Verify both readings before splitting at the change of script.
    if term.starts_with(|c: char| c.is_kanji())
        && let Some(index) = term.find(|c: char| c.is_katakana())
        && let (base, loan) = term.split_at(index)
        && loan.chars().all(|c| c.is_katakana() || c == 'ー')
        && let Some(sound) = reading.to_hiragana().strip_suffix(&loan.to_hiragana())
        && local_matches(base).iter().any(|word| word.reading == sound)
    {
        return format!("{} {}", segmented_romaji(base, sound), segmented_romaji(loan, loan));
    }
    if let Some(base) = term.strip_suffix("ウイルス")
        && !base.is_empty()
        && let Some(sound) = reading.to_hiragana().strip_suffix("ういるす")
        && local_matches(base).iter().any(|word| word.reading.to_hiragana() == sound)
    {
        return format!("{} uirusu", segmented_romaji(base, sound));
    }
    // These constructions can be linked as one entry even when する is inflected.
    for (kana, kanji, roman) in [("ように", "様に", "you"), ("ことに", "事に", "koto")] {
        if let Some((base, verb)) = term.rsplit_once(kana).or_else(|| term.rsplit_once(kanji))
            && let Some((sound, ending)) = reading.rsplit_once(kana)
            && ending == verb
            && conjugation::forms("する", Class::Suru.bit())
                .iter()
                .any(|form| form.variants.iter().any(|variant| variant == verb))
        {
            let mut parts = Vec::new();
            if !base.is_empty() {
                parts.push(segmented_romaji(base, sound));
            }
            let ending = if verb == "しませんでした" {
                "shimasen deshita".to_owned()
            } else {
                verb.to_romaji()
            };
            parts.push(format!("{roman} ni {ending}"));
            return parts.join(" ");
        }
    }
    // Keep the object particle audible even when the inflected verb is
    // written entirely in kana and has no standalone dictionary entry.
    if let Some((object, verb)) = term.split_once('を')
        && !verb.is_empty()
        && let Some((noun, sound)) = reading.split_once('を')
        && local_matches(object).iter().any(|word| word.reading == noun)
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
        && let Some(rest) = reading.strip_prefix(particle)
        && (records::<Entry>(term).iter().any(|entry| {
            entry
                .forms
                .iter()
                .any(|[written, sound]| written == term && sound == reading)
                && entry.senses.iter().any(|sense| {
                    sense
                        .pos
                        .iter()
                        .any(|pos| matches!(pos.as_str(), "exp" | "prt"))
                })
        }) || sentence_exact(chars.as_str(), "", "", "").is_some_and(|word| {
            word.reading == rest && word.pos.iter().any(|pos| pos.starts_with('v'))
        }))
    {
        let roman = match particle {
            'は' => "wa".into(),
            'へ' => "e".into(),
            'を' => "o".into(),
            _ => particle.to_string().to_romaji(),
        };
        return format!("{roman} {}", segmented_romaji(chars.as_str(), rest));
    }
    let mut segmenter = RomajiSegmenter::default();
    segmenter
        .split(term, &reading.to_hiragana(), true)
        .map_or_else(|| reading.to_romaji(), |(_, words)| words.join(" "))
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
        if length == 1 && kanji == 0 {
            return vec![];
        }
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
                            && !sense.pos.iter().any(|p| {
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
                            })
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
                            kanji.saturating_sub(2) * 4
                        };
                        5 + usize::from(!entry.common && kanji > 0) * 2
                            + usize::from(length == 1) * 2
                            + if expression { 10 } else { compound }
                    })
                    .min();
                if let Some(cost) = cost {
                    candidates.push(RomajiCandidate {
                        reading: reading.to_hiragana(),
                        cost,
                        roman: None,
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
                        .map(|tail| format!("{} {}", root.to_romaji(), tail.to_romaji()))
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
            let particle = matches!(
                prefix,
                "は" | "が" | "を" | "に" | "へ" | "で" | "と" | "の" | "も" | "か" | "ね" | "よ"
            );
            let mut candidates = self
                .candidates
                .entry(prefix)
                .or_insert_with(|| Self::lexical_candidates(prefix, first && end == term.len()))
                .clone();
            if !first && particle {
                candidates.push(RomajiCandidate {
                    reading: prefix.to_owned(),
                    cost: 1,
                    roman: None,
                });
            }
            if !first
                && matches!(
                    prefix,
                    "です"
                        | "でした"
                        | "ございます"
                        | "ください"
                        | "ありません"
                        | "します"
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
                let roman = match (particle, prefix) {
                    (true, "は") => "wa".to_owned(),
                    (true, "へ") => "e".to_owned(),
                    (true, "を") => "o".to_owned(),
                    _ => candidate
                        .roman
                        .unwrap_or_else(|| candidate.reading.to_romaji()),
                };
                tail.insert(0, roman);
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
        ("私 は 学生", "わたし は がくせい", "watashi ha gakusei"),
    ] {
        assert_eq!(segmented_romaji(term, reading), expected, "{term}");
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
    let kana = if q.is_ascii() {
        q.to_hiragana()
    } else {
        q.to_owned()
    };
    if !kana.chars().any(|c| c.is_ascii_alphabetic()) {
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

fn sentence_exact(text: &str, sentence: &str, before: &str, after: &str) -> Option<Word> {
    sentence_exact_with_example(text, sentence, before, after).map(|(word, _)| word)
}

fn sentence_exact_with_example(
    text: &str,
    sentence: &str,
    before: &str,
    after: &str,
) -> Option<(Word, bool)> {
    use wana_kana::IsJapaneseChar;
    let follows_number = before.ends_with(|c: char| c.is_japanese_number() || c.is_numeric());
    // Only choose among attested dictionary readings. The same spelling can
    // occur twice in one sentence with different grammatical roles.
    let preferred = match text {
        "何" if after.starts_with(['だ', 'で', 'の']) => "なん",
        "何時"
            if after.starts_with(['に', 'か', 'ま', 'で', 'だ', 'ご', '頃', '半', '？', '?']) =>
        {
            "なんじ"
        }
        "彼" => "かれ",
        "一日" | "１日" if before.ends_with('月') => "ついたち",
        "一日" | "１日" => "いちにち",
        "一月" => "いちがつ",
        "時" if follows_number => "じ",
        _ => "",
    };
    let length = text.chars().count();
    let mut entries = records::<Entry>(text);
    if length >= 2 && text.chars().all(|c| c.is_kana()) {
        let reading = text.to_hiragana();
        for key in records::<Vec<String>>(&format!("@{reading}"))
            .into_iter()
            .flatten()
        {
            if key != text {
                entries.extend(records::<Entry>(&key));
            }
        }
    }
    entries
        .into_iter()
        .rev()
        .filter_map(|mut entry| {
            let [term, reading] = entry
                .forms
                .iter()
                .find(|[term, reading]| term == text || reading == text)?
                .clone();
            entry.restrict(&term, &reading);
            let example_matches = entry
                .senses
                .iter()
                .any(|sense| sense.examples.iter().any(|[ja, _, _]| ja == sentence));
            let primary = entry.forms.first().is_some_and(|form| form[0] == text);
            let word = entry.as_word(&term, &reading)?;
            Some((example_matches, primary, word))
        })
        .max_by_key(|(example_matches, primary, word)| {
            let counter = word.pos.iter().any(|pos| pos == "ctr");
            let standalone = word
                .pos
                .iter()
                .any(|pos| !matches!(pos.as_str(), "pref" | "suf" | "n-pref" | "n-suf" | "ctr"));
            (
                word.reading == preferred,
                *example_matches,
                length == 1 && word.pos.iter().any(|pos| pos == "prt"),
                word.common,
                matches!(
                    (text, word.term.as_str()),
                    ("わたし", "私") | ("いる", "居る") | ("する", "為る")
                ) || (text == "こと"
                    && after.starts_with(['が', 'を', 'に', 'は'])
                    && word.term == "事"),
                if follows_number { counter } else { standalone },
                *primary,
                word.term == text,
            )
        })
        .map(|(example_matches, _, word)| (word, example_matches))
}

fn sentence_inflected(text: &str, before: &str) -> Option<Word> {
    let candidates: Vec<_> = deinflected_matches(text)
        .into_iter()
        .filter(|w| w.common)
        .collect();
    if candidates.len() < 2 {
        return candidates.into_iter().next();
    }
    // Deconjugation sorts ties alphabetically. Use the preceding particle
    // for transitivity and break remaining ties by dictionary reading order.
    candidates.into_iter().min_by_key(|word| {
        let preferred = match word.term.as_str() {
            "行く" | "行う" => Some((word.term == "行う") == before.ends_with('を')),
            "空く" if before.ends_with("腹が") => Some(word.reading == "すく"),
            "空く" if before.ends_with("席が") || before.ends_with("時間が") => {
                Some(word.reading == "あく")
            }
            "為る" if word.reading == "する" => Some(true),
            "居る" if word.reading == "いる" => Some(true),
            _ => None,
        };
        let primary = records::<Entry>(&word.term).into_iter().any(|e| {
            e.common
                && e.forms
                    .first()
                    .is_some_and(|[term, reading]| term == &word.term && reading == &word.reading)
        });
        (
            match preferred {
                Some(true) => 0,
                None => 1,
                Some(false) => 2,
            },
            !primary,
        )
    })
}

fn sentence_candidate(text: &str, sentence: &str, before: &str, after: &str) -> Option<Word> {
    use wana_kana::IsJapaneseChar;
    // JMdict lists the past expression with ございました written in kana.
    if matches!(text, "有難う御座いました" | "ありがとう御座いました") {
        return sentence_exact("ありがとうございました", sentence, before, after);
    }
    // In ませんでした the past copula belongs together, even when the
    // preceding expression has already consumed the negative ending.
    if text == "でした" && before.ends_with("ません") {
        return sentence_exact("です", sentence, before, after);
    }
    // して and います have unrelated dictionary homophones. Resolve verb
    // constructions the same way whether or not an auxiliary was split off.
    let auxiliary = (text == "して"
        && (before.ends_with('を') || after.starts_with(['い', 'く', 'み', 'も'])))
        || (matches!(text, "います" | "いた" | "いない" | "いました")
            && before.ends_with(['て', 'で', 'が', 'に', 'は', 'も']));
    if auxiliary {
        return sentence_inflected(text, before)
            .or_else(|| sentence_exact(text, sentence, before, after));
    }
    let exact = sentence_exact(text, sentence, before, after);
    if exact.is_none() && text.chars().nth(1).is_some() && text.ends_with(|ch: char| ch.is_kana()) {
        return sentence_inflected(text, before);
    }
    exact
}

// Split a productive construction at a verified basic verb form. The
// remaining kana must begin with an attested auxiliary or grammatical word.
fn sentence_construction_prefix(chars: &[char], length: usize, word: &Word) -> Option<usize> {
    let text: String = chars.iter().collect();
    let surface: String = chars[..length].iter().collect();
    // Preserve the headword link for an inflected adjective, a quotation
    // or a nominalized verb, and let the next token carry the grammar.
    if word.inflection.is_some() || word.pos.iter().any(|p| p == "exp") {
        if surface.starts_with("ことがあ") {
            return Some(2);
        }
        for suffix in ["です", "でした", "でしょう"] {
            if let Some((prefix, _)) = surface.split_once(suffix)
                && !prefix.is_empty()
                && !prefix.ends_with("ません")
            {
                return Some(prefix.chars().count());
            }
        }
        if surface.ends_with('と')
            && text[surface.len()..].starts_with(['思', '言', '考', '聞', '感'])
        {
            return Some(length - 1);
        }
    }
    for count in (2..length).rev() {
        if !matches!(chars[count - 1], 'て' | 'で' | 'ば') {
            continue;
        }
        let prefix: String = chars[..count].iter().collect();
        let rest = &text[prefix.len()..];
        let auxiliary = rest
            .strip_prefix('も')
            .filter(|_| !rest.starts_with("もら"))
            .unwrap_or(rest);
        // These are productive continuations of te-forms and conditionals.
        let stems = [
            "もら",
            "いただ",
            "くださ",
            "くれ",
            "あげ",
            "しま",
            "み",
            "い",
            "お",
            "ある",
            "あっ",
            "よ",
            "なら",
            "なり",
            "ほし",
        ];
        if stems.iter().any(|stem| auxiliary.starts_with(stem))
            && deinflected_matches(&prefix).iter().any(|base| {
                base.common
                    && base.inflection.as_ref().is_some_and(|inflection| {
                        inflection.analyses.iter().any(|analysis| {
                            analysis.label.ends_with("Te-form")
                                || analysis.label.ends_with("Conditional")
                        })
                    })
            })
        {
            return Some(count);
        }
    }
    if word.inflection.is_some() {
        [&word.term, &word.reading].into_iter().find_map(|base| {
            let rest = text.strip_prefix(base)?;
            ((rest.starts_with("ことが") || rest.starts_with("です"))
                && base.chars().count() < length)
                .then_some(base.chars().count())
        })
    } else {
        None
    }
}

fn particle_continuation(next: &str, sentence: &str, overlaps_rare_reading: bool) -> bool {
    let common_predicate = |word: &Word| {
        word.common
            && word.pos.iter().any(|pos| {
                pos.starts_with('v') || matches!(pos.as_str(), "adv" | "adj-i" | "adj-na")
            })
    };
    sentence_exact_with_example(next, sentence, "", "").is_some_and(|(word, example)| {
        use wana_kana::IsJapaneseChar;
        // Prefer が + お上手 or が + お金 over the rare reading がお (顔).
        // A dictionary example or an explicit spelling with kanji can
        // establish the boundary even for nouns and less common words.
        common_predicate(&word)
            || (overlaps_rare_reading
                && (example || (word.term == next && next.chars().any(|ch| ch.is_kanji()))))
    }) || deinflected_matches(next).iter().any(common_predicate)
}

/// Dictionary-backed word boundaries in a Japanese sentence, using character offsets.
pub fn sentence_words(sentence: &str) -> Vec<(std::ops::Range<usize>, Word)> {
    use wana_kana::IsJapaneseChar;
    if !available() {
        return Vec::new();
    }
    let chars: Vec<char> = sentence.chars().collect();
    let offsets: Vec<_> = sentence
        .char_indices()
        .map(|(i, _)| i)
        .chain([sentence.len()])
        .collect();
    let mut words: Vec<(std::ops::Range<usize>, Word)> = Vec::new();
    let mut start = 0;
    while start < chars.len() {
        let before = &sentence[..offsets[start]];
        let digit = |ch: char| ch.is_ascii_digit() || ('０'..='９').contains(&ch);
        // JMdict spells numeric counters with full-width digits. Look up
        // the complete number and unit together, never a suffix of a number.
        if digit(chars[start]) {
            let n = chars[start..].iter().take_while(|&&c| digit(c)).count();
            if n <= 3 && chars.get(start + n).is_some_and(|ch| ch.is_kanji()) {
                let end = start + n + 1;
                let key: String = chars[start..end]
                    .iter()
                    .map(|&ch| {
                        if ch.is_ascii_digit() {
                            char::from_u32(ch as u32 + 0xfee0).unwrap()
                        } else {
                            ch
                        }
                    })
                    .collect();
                if let Some(word) =
                    sentence_exact(&key, sentence, before, &sentence[offsets[end]..])
                {
                    words.push((start..end, word));
                    start = end;
                    continue;
                }
            }
            start += n;
            continue;
        }
        let count = chars[start..]
            .iter()
            .take(12)
            .take_while(|c| c.is_kana() || c.is_kanji() || **c == '々')
            .count();
        let mut found = None;
        for length in (1..=count).rev() {
            let text = &sentence[offsets[start]..offsets[start + length]];
            let after = &sentence[offsets[start + length]..];
            // Keep the quotation particle separate from a following name.
            if length > 1 && chars[start] == 'と' && before.ends_with(['」', '』']) {
                continue;
            }
            // These combinations contain a separate topic particle even when
            // the dictionary also lists the whole expression.
            if matches!(
                text,
                "には"
                    | "では"
                    | "とは"
                    | "へは"
                    | "からは"
                    | "までは"
                    | "よりは"
                    | "これは"
                    | "それは"
                    | "あれは"
                    | "何を"
                    | "何の"
            ) || (matches!(text, "今日は" | "今晩は")
                && after
                    .trim_start()
                    .starts_with(|c: char| c.is_alphanumeric()))
                || (text == "何で"
                    && (after.starts_with('す')
                        || after.starts_with("した")
                        || after.starts_with("しょう")))
            {
                continue;
            }
            if let Some(word) = sentence_candidate(text, sentence, before, after) {
                if let Some(prefix_len) =
                    sentence_construction_prefix(&chars[start..start + count], length, &word)
                {
                    let (head, tail) = sentence.split_at(offsets[start + prefix_len]);
                    if let Some(base) =
                        sentence_candidate(&head[before.len()..], sentence, before, tail)
                    {
                        found = Some((prefix_len, base));
                        break;
                    }
                }
                let topic = matches!(chars[start], 'は' | 'も');
                let continuation_min_length = length.saturating_sub(1);
                let rare_reading =
                    !word.common && word.term != text && text.chars().all(|ch| ch.is_kana());
                // A kana homograph can swallow a particle and the beginning of
                // a following word (e.g. がよく as 我欲). Prefer a common verb,
                // adjective or adverb after a particle in context.
                if length > 1
                    && !(text == "でした" && before.ends_with("ません"))
                    && matches!(
                        chars[start],
                        'に' | 'が' | 'を' | 'へ' | 'で' | 'と' | 'は' | 'も'
                    )
                    && count > continuation_min_length
                    && words.last().is_some_and(|(range, previous)| {
                        range.end == start
                            && (!(topic || count == length)
                                || (chars[start] == 'も'
                                    && matches!(chars[start - 1], 'て' | 'で'))
                                || previous
                                    .pos
                                    .iter()
                                    .any(|pos| matches!(pos.as_str(), "n" | "pn" | "num")))
                    })
                    && (continuation_min_length..count).rev().any(|next_len| {
                        let next = &sentence[offsets[start + 1]..offsets[start + 1 + next_len]];
                        particle_continuation(next, sentence, rare_reading && next_len >= length)
                    })
                    && let Some(particle) =
                        sentence_exact(&chars[start].to_string(), sentence, "", "")
                    && particle.pos.iter().any(|pos| pos == "prt")
                {
                    found = Some((1, particle));
                    break;
                }
                // A word starting with は can straddle a topic boundary, as in
                // 犬はしっぽ. Prefer the particle when it exposes a longer common word.
                if length > 1
                    && chars[start] == 'は'
                    && words.last().is_some_and(|(range, previous)| {
                        range.end == start
                            && (!previous.pos.iter().any(|pos| pos == "prt")
                                || matches!(
                                    previous.term.as_str(),
                                    "に" | "で" | "と" | "へ" | "から" | "まで" | "より"
                                ))
                    })
                    && (length..count).rev().any(|next_len| {
                        let next: String = chars[start + 1..start + 1 + next_len].iter().collect();
                        sentence_exact(&next, sentence, "", "").is_some_and(|word| word.common)
                    })
                    && let Some(particle) = sentence_exact("は", sentence, "", "")
                {
                    found = Some((1, particle));
                    break;
                }
                found = Some((length, word));
                break;
            }
        }
        if let Some((length, word)) = found {
            words.push((start..start + length, word));
            start += length;
        } else {
            start += 1;
        }
    }
    words
}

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
    basic.or_else(|| {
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
        let words = sentence_words(sentence);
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
        let words = sentence_words("ありがとう。また、次の日にくるようにします。");
        assert!(
            words
                .iter()
                .any(|(_, word)| word.term == "日" && word.reading == "ひ")
        );
        let words = sentence_words("人は学生です。");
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
}
