//! Compact example pairs. Only explicitly pinned examples go into library.json.
use crate::{
    data::{self, Library, Word},
    learning::{Learning, Skill},
    quiz::Target,
    reference, tatoeba,
};
use rand::seq::SliceRandom;
use serde::{Deserialize, Serialize};
use std::{
    collections::{HashMap, HashSet},
    sync::{OnceLock, mpsc},
};
use unicode_normalization::UnicodeNormalization;
use wana_kana::{ConvertJapanese, IsJapaneseChar};

#[derive(Clone, Serialize, Deserialize)]
pub struct Example {
    pub ja: String,
    #[serde(skip)]
    key: OnceLock<String>,
    // Keep each translation paired with its own contributor and licence.
    pub translations: Vec<[String; 2]>,
}

impl Example {
    // A content key keeps schedule records small and identical across sources,
    // regardless of changes to credits or English translations.
    fn key(&self) -> &str {
        use sha1::{Digest, Sha1};
        self.key
            .get_or_init(|| format!("{:x}", Sha1::digest(self.ja.as_bytes()))[..24].to_owned())
    }

    pub fn local(ja: &str, en: &str, credit: &str) -> Self {
        let source = if credit.is_empty() {
            "Kotoba".to_string()
        } else {
            format!("Tatoeba {credit} · CC BY 2.0 FR")
        };
        Self {
            ja: ja.into(),
            key: OnceLock::new(),
            translations: vec![[en.into(), source]],
        }
    }

    pub fn online(sentence: &tatoeba::Sentence) -> Option<Self> {
        if sentence.lang.as_deref() != Some("jpn") {
            return None;
        }
        let mut translations: Vec<[String; 2]> = Vec::new();
        for t in sentence
            .translations
            .iter()
            .filter(|t| t.lang.as_deref() == Some("eng"))
        {
            if !t.text.trim().is_empty() && !translations.iter().any(|[text, _]| text == &t.text) {
                translations.push([
                    t.text.clone(),
                    format!("{} / {}", sentence.credit(), t.credit()),
                ]);
            }
        }
        let example = Self {
            ja: sentence.text.clone(),
            key: OnceLock::new(),
            translations,
        };
        example.valid().then_some(example)
    }

    pub fn valid(&self) -> bool {
        !self.ja.trim().is_empty()
            && self.ja.chars().count() <= 120
            && !self.ja.contains(['\n', '\r'])
            && self
                .translations
                .first()
                .is_some_and(|[en, _]| !en.trim().is_empty())
    }

    // Never mask part of a longer kanji compound or an arbitrary kana substring.
    pub fn focus(&self, word: &Word) -> bool {
        let term = &word.term;
        if term.is_empty() || self.ja.matches(term).count() != 1 {
            return false;
        }
        let Some((left, right)) = self.ja.split_once(term) else {
            return false;
        };
        if left.trim().is_empty() && right.chars().all(|c| !c.is_alphanumeric()) {
            return false;
        }
        let kanji = |c: char| c.is_kanji() || c == '々';
        if !term.chars().any(kanji) {
            return !left.ends_with(char::is_alphanumeric)
                && !right.starts_with(char::is_alphanumeric);
        }
        !(term.starts_with(kanji) && left.ends_with(kanji)
            || term.ends_with(kanji) && right.starts_with(kanji))
    }

    fn eligible(&self, word: &Word) -> [bool; 6] {
        let focus = self.focus(word);
        Skill::SENTENCES.map(|skill| match skill {
            Skill::Context => focus,
            Skill::ContextReading => {
                focus && !word.reading.trim().is_empty() && word.term.chars().any(|c| c.is_kanji())
            }
            Skill::Reconstruction => self.ja.chars().count() <= 48 && parts(self, word).len() >= 3,
            _ => true,
        })
    }
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct ReadingOverride {
    pub start: usize,
    pub end: usize,
    pub term: String,
    pub reading: String,
}

#[derive(Serialize, Deserialize)]
pub struct Pinned {
    pub example: Example,
    pub word: Word,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub readings: Vec<ReadingOverride>,
}

impl Pinned {
    pub fn new(word: &Word, example: Example) -> Self {
        Self {
            example,
            word: Word::new(&word.term, &word.reading, &word.meanings[0], &word.kind),
            readings: Vec::new(),
        }
    }
}

pub fn word_id(word: &Word) -> String {
    format!("{}:{}{}", word.term.len(), word.term, word.reading)
}

type PreparedExamples = Vec<(Example, [bool; 6])>;
type WarmExamples = HashMap<String, PreparedExamples>;

#[derive(Default)]
pub struct Catalog {
    // A small, stable selection per saved word. No full dictionary entries or audio.
    local: HashMap<String, PreparedExamples>,
    featured: Vec<(Word, Example)>,
    warm: Option<mpsc::Receiver<WarmExamples>>,
}

fn prepare_word_examples(word: &Word, featured: &[(Word, Example)]) -> PreparedExamples {
    let mut pairs = examples(word);
    pairs.extend(
        featured
            .iter()
            .filter(|(f, example)| word.same(f) || example.focus(word))
            .map(|(_, example)| example.clone()),
    );
    // Compute the word boundaries once, outside the UI repaint loop.
    pairs
        .into_iter()
        .map(|e| {
            let eligible = e.eligible(word);
            (e, eligible)
        })
        .collect()
}

fn examples(word: &Word) -> Vec<Example> {
    let Some(entry) = reference::find(&word.term, &word.reading, &word.meanings[0]) else {
        return vec![];
    };
    let mut examples: Vec<Example> = vec![];
    for [ja, en, credit] in entry.senses.iter().flat_map(|sense| &sense.examples) {
        let pair = Example::local(ja, en, credit);
        if !pair.valid() {
            continue;
        }
        if let Some(other) = examples.iter_mut().find(|e| e.ja == *ja) {
            if !other.translations.iter().any(|[text, _]| text == en) {
                other.translations.extend(pair.translations);
            }
        } else {
            examples.push(pair);
        }
    }
    examples.sort_by_key(|e| (!e.focus(word), e.ja.chars().count()));
    examples.truncate(3);
    examples
}

impl Catalog {
    fn ensure_featured(&mut self) {
        if self.featured.is_empty() {
            self.featured = data::featured()
                .into_iter()
                .map(|(word, ja, en)| (word, Example::local(ja, en, "")))
                .collect();
        }
    }

    /// Precompute local example selections in the background without requesting
    /// UI repaints, keeping the first Dashboard frame responsive.
    pub fn start_warm(&mut self, library: &Library) {
        if !reference::available() || self.warm.is_some() {
            return;
        }
        self.ensure_featured();
        let mut seen = HashSet::new();
        let mut pending = Vec::new();
        for word in library.lists.iter().flat_map(|list| &list.words) {
            let id = word_id(word);
            if !self.local.contains_key(&id) && seen.insert(id.clone()) {
                pending.push((id, word.clone()));
            }
        }
        if pending.is_empty() {
            return;
        }
        let featured = self.featured.clone();
        let (tx, rx) = mpsc::channel();
        self.warm = Some(rx);
        std::thread::spawn(move || {
            let mut prepared = HashMap::with_capacity(pending.len());
            for (id, word) in pending {
                prepared.insert(id, prepare_word_examples(&word, &featured));
            }
            let _ = tx.send(prepared);
        });
    }

    pub fn poll_warm(&mut self) -> bool {
        let Some(rx) = &self.warm else {
            return false;
        };
        match rx.try_recv() {
            Ok(prepared) => {
                self.warm = None;
                let mut added = false;
                for (id, entries) in prepared {
                    if let std::collections::hash_map::Entry::Vacant(slot) = self.local.entry(id) {
                        slot.insert(entries);
                        added = true;
                    }
                }
                added
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.warm = None;
                false
            }
            Err(mpsc::TryRecvError::Empty) => false,
        }
    }

    pub fn pool<'a>(&'a mut self, library: &'a Library, list: Option<usize>) -> Vec<Target<'a>> {
        self.poll_warm();
        let words = library
            .lists
            .iter()
            .enumerate()
            .filter(|(i, _)| list.is_none_or(|n| *i == n))
            .flat_map(|(_, l)| &l.words);
        let mut pool = Target::collect(words);
        let anchors: Vec<_> = pool
            .iter()
            .filter(|t| t.skill == Skill::Meaning)
            .map(|t| (t.id.clone(), t.word))
            .collect();
        self.ensure_featured();
        let active: HashSet<_> = anchors.iter().map(|(id, _)| id.as_str()).collect();
        if list.is_none() {
            self.local.retain(|id, _| active.contains(id.as_str()));
        }
        for (id, word) in &anchors {
            if !self.local.contains_key(id) {
                self.local
                    .insert(id.clone(), prepare_word_examples(word, &self.featured));
            }
        }

        let mut seen = HashSet::new();
        let mut add = |word: &'a Word, example: &'a Example, eligible: [bool; 6]| {
            for (skill, available) in Skill::SENTENCES.into_iter().zip(eligible) {
                if !available {
                    continue;
                }
                let contextual = matches!(skill, Skill::Context | Skill::ContextReading);
                let focus = contextual.then_some((&word.term, &word.reading));
                if seen.insert((skill, example.key(), focus)) {
                    let id = if contextual {
                        format!("{}|{}", word_id(word), example.key())
                    } else {
                        example.key().to_owned()
                    };
                    pool.push(Target {
                        skill,
                        id,
                        word,
                        example: Some(example),
                    });
                }
            }
        };
        for pinned in &library.sentences {
            if list.is_none() || active.contains(word_id(&pinned.word).as_str()) {
                add(
                    &pinned.word,
                    &pinned.example,
                    pinned.example.eligible(&pinned.word),
                );
            }
        }
        for (id, word) in &anchors {
            for (example, eligible) in &self.local[id] {
                add(word, example, *eligible);
            }
        }
        // Standalone builds still have a small bilingual corpus.
        if !reference::available() && list.is_none() && !anchors.is_empty() {
            for (word, example) in &self.featured {
                add(word, example, example.eligible(word));
            }
        }
        pool
    }
}

// Prefer recently practiced or struggling vocabulary, then minimize unfamiliar
// kanji and sentence length. Compute only when choosing a session.
pub fn difficulty(
    t: &Target<'_>,
    learning: &Learning,
    now: chrono::DateTime<chrono::Local>,
) -> i32 {
    let Some(example) = t.example else { return 0 };
    let mut cost = example.ja.chars().count() as i32;
    for c in example.ja.chars().filter(|c| c.is_kanji()) {
        let key = c.to_string();
        let known = [Skill::KanjiMeaning, Skill::KanjiReading, Skill::Recognition]
            .into_iter()
            .filter_map(|s| learning.get(s, &key))
            .map(|c| {
                if c.mastered() {
                    3
                } else if c.weak() {
                    0
                } else {
                    1
                }
            })
            .sum::<i32>();
        cost += (6 - known).max(0);
    }
    let id = word_id(t.word);
    let familiarity = [Skill::Meaning, Skill::Reading, Skill::Listening]
        .into_iter()
        .filter_map(|s| learning.get(s, &id))
        .map(|c| {
            let weight = if c.weak() {
                75
            } else if c.mastered() {
                15
            } else {
                50
            };
            weight + if c.recent(now) { 40 } else { 0 }
        })
        .max()
        .unwrap_or(0);
    cost - familiarity - if example.focus(t.word) { 12 } else { 0 }
}

pub fn normalize(text: &str) -> String {
    text.nfkc()
        .filter(|c| c.is_alphanumeric() || *c == 'ー')
        .collect::<String>()
        .to_hiragana()
}

// Use intact spans from the source. Never invent substitute words or assume
// that a different grammatical order is necessarily wrong.
fn parts(example: &Example, word: &Word) -> Vec<String> {
    let mut pieces = Vec::new();
    let mut current = String::new();
    let mut remaining = example.ja.as_str();
    let focus = example.focus(word);
    while !remaining.is_empty() {
        if focus && remaining.starts_with(&word.term) {
            if !current.is_empty() {
                pieces.push(std::mem::take(&mut current));
            }
            pieces.push(word.term.clone());
            remaining = &remaining[word.term.len()..];
        } else {
            let c = remaining.chars().next().unwrap();
            current.push(c);
            remaining = &remaining[c.len_utf8()..];
            // Prefer phrase boundaries over splitting particles out of kana words.
            if matches!(c, '、' | '。' | '！' | '？')
                || c.is_kana() && remaining.starts_with(|next: char| next.is_kanji())
            {
                pieces.push(std::mem::take(&mut current));
            }
        }
    }
    if !current.is_empty() {
        pieces.push(current);
    }
    if pieces
        .last()
        .is_some_and(|p| !p.chars().any(char::is_alphanumeric))
        && pieces.len() > 1
    {
        let punctuation = pieces.pop().unwrap();
        pieces.last_mut().unwrap().push_str(&punctuation);
    }
    pieces
}

pub struct Exercise {
    pub example: Example,
    pub input: String,
    pub revealed: bool,
    pub readings: bool,
    pub tiles: Vec<String>,
    pub order: Vec<usize>,
}

impl Exercise {
    pub fn new(example: &Example, word: &Word, skill: Skill) -> Self {
        let mut tiles = Vec::new();
        if skill == Skill::Reconstruction {
            tiles = parts(example, word);
            tiles.shuffle(&mut rand::rng());
            if tiles.concat() == example.ja {
                tiles.rotate_left(1);
            }
        }
        Self {
            example: example.clone(),
            input: String::new(),
            revealed: false,
            readings: false,
            tiles,
            order: vec![],
        }
    }

    pub fn assembled(&self) -> String {
        self.order.iter().map(|&i| self.tiles[i].as_str()).collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::quiz::Quiz;

    #[test]
    fn bilingual_pins_keep_distinct_translations_and_credits_across_restart() {
        let sentence: tatoeba::Sentence = serde_json::from_value(serde_json::json!({
            "id":12,"lang":"jpn","text":"猫が寝ている。","license":"CC BY 2.0 FR","owner":"A",
            "translations":[
                {"id":25,"lang":"eng","text":"The cat is sleeping.","owner":"B","license":"CC BY 2.0 FR"},
                {"id":26,"lang":"eng","text":"A cat is asleep.","owner":"C","license":"CC0"},
                {"id":27,"lang":"eng","text":"A cat is asleep.","license":"CC0"},
                {"id":28,"lang":"deu","text":"Die Katze schläft.","license":"CC0"}
            ]
        })).unwrap();
        let example = Example::online(&sentence).unwrap();
        assert_eq!(example.translations.len(), 2);
        assert!(example.translations[1][1].contains("#26"));
        assert!(example.translations[1][1].contains("#12"));
        let mut library = Library::default();
        library.lists.clear();
        library.sentences.push(Pinned::new(
            &Word::new("猫", "ねこ", "Cat", "Noun"),
            example,
        ));
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("test.json");
        library.save(&path).unwrap();
        let saved = Library::load(&path).unwrap();
        let mut catalog = Catalog::default();
        let pool = catalog.pool(&saved, None);
        assert_eq!(pool.len(), 6);
        assert_eq!(
            pool[0].example.unwrap().translations[1][0],
            "A cat is asleep."
        );
        assert!(pool.iter().all(|t| !t.id.contains("寝ている")));
    }

    #[test]
    fn exact_focus_and_reconstruction_use_source_spans() {
        let cat = Word::new("猫", "ねこ", "Cat", "");
        for source in [
            "子猫がいる。",
            "猫舌です。",
            "猫と猫。",
            "猫。",
            "鳥がいる。",
        ] {
            assert!(!Example::local(source, "test", "").focus(&cat));
        }
        let example = Example::local("猫が魚を食べました。", "The cat ate fish.", "");
        assert!(example.focus(&cat));
        assert_eq!(parts(&example, &cat).concat(), example.ja);
        let mut exercise = Exercise::new(&example, &cat, Skill::Reconstruction);
        assert_ne!(exercise.tiles.concat(), example.ja);
        for piece in parts(&example, &cat) {
            let index = exercise
                .tiles
                .iter()
                .enumerate()
                .find(|(i, t)| !exercise.order.contains(i) && **t == piece)
                .unwrap()
                .0;
            exercise.order.push(index);
        }
        assert_eq!(exercise.assembled(), example.ja);
        assert_eq!(
            normalize("　ネコ が、 ねました。"),
            normalize("ねこがねました")
        );
    }

    #[test]
    fn local_sentences_share_schedules_and_prioritize_current_vocabulary() {
        let mut lib = Library::default();
        let cat = lib.lists[0].words[0].clone();
        lib.lists[1].words.push(cat.clone());
        let mut bank = Catalog::default();
        let pool = bank.pool(&lib, None);
        let all: Vec<_> = pool
            .iter()
            .filter(|t| t.word.same(&cat) && t.skill == Skill::Comprehension)
            .collect();
        assert!(!all.is_empty());
        let mut learning = Learning::default();
        let now = chrono::Local::now();
        let target = all[0];
        let before = difficulty(target, &learning, now);
        learning
            .answer(Skill::Meaning, &word_id(&cat), false, now)
            .unwrap();
        let after = difficulty(target, &learning, now);
        assert!(after < before);
        let kanji = target
            .example
            .unwrap()
            .ja
            .chars()
            .find(|c| c.is_kanji())
            .unwrap();
        learning
            .answer(Skill::Recognition, &kanji.to_string(), true, now)
            .unwrap();
        assert!(difficulty(target, &learning, now) < after);
        let key = target.id.clone();
        learning.answer(target.skill, &key, true, now).unwrap();
        assert!(learning.get(Skill::Dictation, &key).is_none());
        let mut quiz = Quiz::build("Example".into(), &all, &pool);
        let q = &mut quiz.questions[0];
        q.pick = Some(0);
        q.exercise.as_mut().unwrap().revealed = true;
        q.exercise.as_mut().unwrap().input = "test".into();
        quiz.index = quiz.questions.len();
        quiz.retry(true);
        assert!(
            quiz.questions
                .iter()
                .all(|q| !q.exercise.as_ref().unwrap().revealed
                    && q.exercise.as_ref().unwrap().input.is_empty())
        );
        let same = bank.pool(&lib, Some(1));
        assert!(
            same.iter()
                .any(|t| t.id == key && t.progress(&learning).is_some())
        );
        assert!(
            serde_json::to_value(&lib)
                .unwrap()
                .get("sentences")
                .is_none()
        );
    }

    #[test]
    fn pinned_reading_overrides_round_trip_and_omit_when_empty() {
        let mut library = Library::default();
        library.lists.clear();
        let word = Word::new("研究", "けんきゅう", "Research", "Noun");
        let plain = Pinned::new(
            &word,
            Example::local("研究を行う。", "Conduct research.", ""),
        );
        let serialized_plain = serde_json::to_value(&plain).unwrap();
        assert!(serialized_plain.get("readings").is_none());

        let mut custom = Pinned::new(
            &word,
            Example::local("研究も行った。", "Conducted research too.", ""),
        );
        custom.readings.push(ReadingOverride {
            start: 3,
            end: 6,
            term: "行く".into(),
            reading: "いった".into(),
        });
        library.sentences.push(plain);
        library.sentences.push(custom);
        let tmp = tempfile::tempdir().unwrap();
        let path = tmp.path().join("library.json");
        library.save(&path).unwrap();
        let loaded = Library::load(&path).unwrap();
        assert!(loaded.sentences[0].readings.is_empty());
        assert_eq!(loaded.sentences[1].readings.len(), 1);
        assert_eq!(loaded.sentences[1].readings[0].reading, "いった");
    }
}
