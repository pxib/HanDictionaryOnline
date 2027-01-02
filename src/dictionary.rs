use crate::{
    conjugation,
    data::{InflectionMatch, Word},
    reference,
};
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use rand::{Rng, SeedableRng, rngs::StdRng, seq::SliceRandom};
use serde::Deserialize;
use std::{
    sync::{
        Arc, LazyLock,
        atomic::{AtomicBool, Ordering},
        mpsc,
    },
    thread,
    time::Duration,
};
use unicode_normalization::UnicodeNormalization;
use wana_kana::ConvertJapanese;

// Jisho supplies human-readable JMdict part-of-speech labels.
pub(crate) fn pos_tag(label: &str) -> String {
    let label = label.to_ascii_lowercase().replace('\'', "");
    let tag = match label.as_str() {
        "ichidan verb" => "v1",
        "ichidan verb - kureru special class" => "v1-s",
        "godan verb - iku/yuku special class" => "v5k-s",
        "godan verb - -aru special class" | "godan verb - aru special class" => "v5aru",
        "godan verb with ru ending (irregular verb)" => "v5r-i",
        "godan verb with u ending (special class)" => "v5u-s",
        "godan verb - uru old class verb (old form of eru)" => "v5uru",
        "suru verb - included" => "vs-i",
        "suru verb - special class" => "vs-s",
        "suru verb" | "noun or participle which takes the aux. verb suru" => "vs",
        "su verb - precursor to the modern suru" => "vs-c",
        "kuru verb - special class" | "kuru verb" => "vk",
        "ichidan verb - zuru verb (alternative form of -jiru verbs)" => "vz",
        "i-adjective" | "adjective (keiyoushi)" => "adj-i",
        "i-adjective (yoi/ii class)" | "adjective (keiyoushi) - yoi/ii class" => "adj-ix",
        "na-adjective" | "adjectival nouns or quasi-adjectives (keiyodoshi)" => "adj-na",
        "expression" | "expressions (phrases, clauses, etc.)" => "exp",
        "transitive" | "transitive verb" => "vt",
        "intransitive" | "intransitive verb" => "vi",
        "irregular nu verb" => "vn",
        "irregular ru verb, plain form ends with -ri" => "vr",
        "nidan verb with u ending (archaic)" => "v2a-s",
        "nidan verb (lower class) with u ending and we conjugation (archaic)" => "v2w-s",
        label if label.starts_with("yodan verb with ") => "v4",
        label if label.starts_with("nidan verb (upper class)") => "v2-k",
        label if label.starts_with("nidan verb (lower class)") => "v2-s",
        _ => {
            if let Some(ending) = label
                .strip_prefix("godan verb with ")
                .and_then(|s| s.strip_suffix(" ending"))
                && matches!(
                    ending,
                    "u" | "ku" | "gu" | "su" | "tsu" | "nu" | "bu" | "mu" | "ru"
                )
            {
                return format!("v5{}", ending.chars().next().unwrap());
            }
            return label;
        }
    };
    tag.to_owned()
}

pub(crate) fn normalize(text: &str) -> String {
    text.nfkc()
        .filter(|&ch| !matches!(ch, '\u{fe00}'..='\u{fe0f}' | '\u{e0100}'..='\u{e01ef}'))
        .flat_map(char::to_lowercase)
        .map(|ch| match ch {
            'ァ'..='ヶ' | 'ヽ'..='ヾ' => char::from_u32(ch as u32 - 0x60).unwrap_or(ch),
            _ => ch,
        })
        .collect()
}

pub(crate) fn inflection_surface(query: &str) -> String {
    let query = normalize(&if crate::romaji::is_romaji_query(query) {
        crate::romaji::parse_query_primary(query).unwrap_or_else(|| query.to_hiragana())
    } else {
        query.to_owned()
    });
    query
        .trim_end_matches(['。', '、', ',', '!', '?', '！', '？'])
        .trim_end()
        .to_owned()
}

pub(crate) fn verified_match(word: &Word, surface: &str) -> bool {
    word.inflection
        .as_ref()
        .is_some_and(|found| !found.analyses.is_empty() && normalize(&found.surface) == surface)
}

pub(crate) fn exact_match(word: &Word, query: &str) -> bool {
    normalize(&word.term) == query || normalize(&word.reading) == query
}

pub(crate) fn prioritize_results(words: &mut [Word], query: &str) {
    let surface = inflection_surface(query);
    let query = normalize(query);
    let verified = words.iter().any(|word| verified_match(word, &surface));
    words.sort_by_cached_key(|word| {
        if verified && verified_match(word, &surface) {
            0
        } else if exact_match(word, &query) || (verified && exact_match(word, &surface)) {
            1
        } else if normalize(&word.term).starts_with(&query)
            || normalize(&word.reading).starts_with(&query)
        {
            2
        } else if normalize(&word.term).contains(&query)
            || normalize(&word.reading).contains(&query)
        {
            3
        } else {
            4
        }
    });
}

#[derive(Deserialize)]
struct Response {
    data: Vec<Entry>,
}
#[derive(Deserialize)]
struct Entry {
    #[serde(default)]
    jlpt: Vec<String>,
    #[serde(default)]
    is_common: bool,
    japanese: Vec<Form>,
    senses: Vec<Sense>,
}
#[derive(Deserialize)]
struct Form {
    word: Option<String>,
    reading: Option<String>,
}
#[derive(Deserialize)]
struct Sense {
    english_definitions: Vec<String>,
    parts_of_speech: Vec<String>,
}

fn parse(response: Response, query: &str) -> Vec<Word> {
    let query = normalize(query);
    response
        .data
        .into_iter()
        .filter_map(|entry| {
            let mut forms = entry.japanese.into_iter();
            let first = forms.next()?;
            let matches = |form: &Form| {
                form.word
                    .as_ref()
                    .is_some_and(|word| normalize(word) == query)
                    || form
                        .reading
                        .as_ref()
                        .is_some_and(|reading| normalize(reading) == query)
            };
            let form = if matches(&first) {
                first
            } else {
                forms.find(matches).unwrap_or(first)
            };
            let term = form.word.or_else(|| form.reading.clone())?;
            let reading = form.reading.unwrap_or_default();
            let kind = entry
                .senses
                .first()?
                .parts_of_speech
                .first()
                .cloned()
                .unwrap_or_default();
            let pos = entry
                .senses
                .iter()
                .flat_map(|s| &s.parts_of_speech)
                .map(|label| {
                    if label.eq_ignore_ascii_case("Suru verb")
                        && normalize(&reading).ends_with("する")
                    {
                        "vs-i".to_owned()
                     } else {
                        pos_tag(label)
                    }
                })
                .collect();
            let meanings: Vec<_> = entry
                .senses
                .into_iter()
                .map(|s| s.english_definitions.join(", "))
                .filter(|s| !s.trim().is_empty())
                .collect();
            (!term.is_empty() && !meanings.is_empty()).then_some(Word {
                term,
                reading,
                kind,
                pos,
                meanings,
                common: entry.is_common,
                inflection: None,
                jlpt: entry
                    .jlpt
                    .iter()
                    .filter_map(|tag| tag.strip_prefix("jlpt-"))
                    .filter(|level| matches!(*level, "n1" | "n2" | "n3" | "n4" | "n5"))
                    .max()
                    .map(str::to_ascii_uppercase)
                    .unwrap_or_default(),
            })
        })
        .collect()
}

fn lookup(query: &str) -> Result<Vec<Word>, ureq::Error> {
    lookup_page(query, 1)
}

pub(crate) fn http_agent() -> &'static ureq::Agent {
    static AGENT: LazyLock<ureq::Agent> = LazyLock::new(|| {
        ureq::Agent::config_builder()
            .timeout_global(Some(Duration::from_secs(10)))
            .user_agent("Kotoba/0.1 (desktop dictionary)")
            .build()
            .into()
    });
    &AGENT
}

fn lookup_page(query: &str, page: u32) -> Result<Vec<Word>, ureq::Error> {
    let url = format!(
        "https://jisho.org/api/v1/search/words?keyword={}&page={page}",
        utf8_percent_encode(query, NON_ALPHANUMERIC)
    );
    let response = http_agent().get(&url).call()?.body_mut().read_json()?;
    Ok(parse(response, query))
}

pub type FeaturedWord = (Word, Option<[String; 3]>);
pub type PendingFeatured = mpsc::Receiver<Vec<FeaturedWord>>;

fn featured_words(
    day: u64,
    lookup: impl FnOnce(&str, u32) -> Result<Vec<Word>, ureq::Error>,
) -> Result<Vec<FeaturedWord>, ureq::Error> {
    let mut rng = StdRng::seed_from_u64(day);
    let query = format!("#jlpt-n{}", rng.random_range(1..=5));
    let page = rng.random_range(1..=8);
    let mut words = lookup(&query, page)?;
    words.sort_by(|a, b| (&a.term, &a.reading).cmp(&(&b.term, &b.reading)));
    words.dedup_by(|a, b| a.same(b));
    words.shuffle(&mut rng);
    Ok(words
        .into_iter()
        .map(|word| {
            let example =
                reference::find(&word.term, &word.reading, &word.meanings[0]).and_then(|entry| {
                    entry
                        .senses
                        .into_iter()
                        .flat_map(|sense| sense.examples)
                        .find(|[ja, en, _]| !ja.is_empty() && !en.is_empty())
                });
            (word, example)
        })
        .collect())
}

pub fn fetch_featured(day: u64, ctx: egui::Context) -> PendingFeatured {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        if send
            .send(featured_words(day, lookup_page).unwrap_or_default())
            .is_ok()
        {
            ctx.request_repaint();
        }
    });
    receive
}

fn verify_online(word: &mut Word, candidates: &conjugation::Candidates, surface: &str) {
    if exact_match(word, surface) {
        return;
    }
    let mut analyses = Vec::new();
    for base in [normalize(&word.term), normalize(&word.reading)] {
        for analysis in candidates.analyses(&base, word.classes(&base), word.transitive(), surface)
        {
            if !analyses.contains(&analysis) {
                analyses.push(analysis);
            }
        }
    }
    if !analyses.is_empty() {
        word.inflection = Some(InflectionMatch {
            surface: surface.to_owned(),
            analyses,
        });
    }
}

#[cfg(test)]
fn online_deinflection(
    words: &mut Vec<Word>,
    query: &str,
    lookup_base: impl Fn(&str) -> Result<Vec<Word>, ureq::Error> + Sync,
) {
    online_deinflection_inner(words, query, lookup_base, &AtomicBool::new(false));
}

fn online_deinflection_inner(
    words: &mut Vec<Word>,
    query: &str,
    lookup_base: impl Fn(&str) -> Result<Vec<Word>, ureq::Error> + Sync,
    cancel: &AtomicBool,
) {
    let surface = inflection_surface(query);
    if !(2..=90).contains(&surface.chars().count())
        || surface.chars().any(|c| c.is_ascii_alphabetic())
    {
        return;
    }
    let candidates = conjugation::candidates(&surface);
    for word in words.iter_mut() {
        verify_online(word, &candidates, &surface);
    }
    // Reuse base forms already returned by Jisho, and resolve the remaining
    // candidates against exact online entries.
    let mut bases: Vec<_> = candidates
        .lookup_terms()
        .filter(|base| {
            !words
                .iter()
                .any(|word| verified_match(word, &surface) && exact_match(word, base))
        })
        .collect();
    bases.sort_by_key(|base| (!candidates.by_base.contains_key(*base), *base));
    for batch in bases.chunks(4) {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        let results = thread::scope(|scope| {
            let handles: Vec<_> = batch
                .iter()
                .map(|base| scope.spawn(|| lookup_base(base)))
                .collect();
            handles
                .into_iter()
                .map(|handle| handle.join().ok())
                .collect::<Vec<_>>()
        });
        let mut succeeded = false;
        for (base, result) in batch.iter().zip(results) {
            let Some(Ok(entries)) = result else { continue };
            succeeded = true;
            for mut word in entries.into_iter().filter(|word| exact_match(word, base)) {
                verify_online(&mut word, &candidates, &surface);
                if !verified_match(&word, &surface) {
                    continue;
                }
                if let Some(existing) = words.iter_mut().find(|w| w.same(&word)) {
                    existing.merge_inflection(&word);
                } else {
                    words.push(word);
                }
            }
        }
        if !succeeded {
            break;
        }
    }
}

pub struct Pending {
    rx: mpsc::Receiver<Result<(Vec<Word>, bool), String>>,
    cancel: Arc<AtomicBool>,
}

impl Pending {
    pub fn try_recv(&self) -> Result<Result<(Vec<Word>, bool), String>, mpsc::TryRecvError> {
        self.rx.try_recv()
    }

    #[cfg(test)]
    pub(crate) fn from_receiver(rx: mpsc::Receiver<Result<(Vec<Word>, bool), String>>) -> Self {
        Self {
            rx,
            cancel: Arc::new(AtomicBool::new(false)),
        }
    }
}

impl Drop for Pending {
    fn drop(&mut self) {
        self.cancel.store(true, Ordering::Relaxed);
    }
}

pub fn search(query: String, ctx: egui::Context) -> Pending {
    let (send, receive) = mpsc::channel();
    let cancel = Arc::new(AtomicBool::new(false));
    let cancelled = Arc::clone(&cancel);
    thread::spawn(move || {
        let local = crate::reference::deinflected_matches(&query);
        if cancelled.load(Ordering::Relaxed) {
            return;
        }
        if !local.is_empty() {
            if send.send(Ok((local.clone(), false))).is_err() {
                return;
            }
            ctx.request_repaint();
        }
        if cancelled.load(Ordering::Relaxed) {
            return;
        }
        let result = match lookup(&query) {
            Ok(mut words) => {
                if !reference::available() {
                    online_deinflection_inner(&mut words, &query, lookup, &cancelled);
                }
                if cancelled.load(Ordering::Relaxed) {
                    return;
                }
                for word in local {
                    if let Some(existing) = words.iter_mut().find(|w| w.same(&word)) {
                        existing.merge_inflection(&word);
                    } else {
                        words.push(word);
                    }
                }
                prioritize_results(&mut words, &query);
                Ok((words, true))
            }
            Err(err) => Err(err.to_string()),
        };
        if !cancelled.load(Ordering::Relaxed) && send.send(result).is_ok() {
            ctx.request_repaint();
        }
    });
    Pending {
        rx: receive,
        cancel,
    }
}

pub fn frequency_rank(term: &str) -> Option<usize> {
    use std::collections::HashMap;
    use std::sync::OnceLock;

    static RANKS: OnceLock<HashMap<&str, usize>> = OnceLock::new();
    let ranks = RANKS.get_or_init(|| {
        include_str!("../assets/ja_50k.txt")
            .lines()
            .enumerate()
            .filter_map(|(index, line)| {
                let (spelling, _) = line.rsplit_once(' ')?;
                Some((spelling, index + 1))
            })
            .collect()
    });
    ranks.get(term).copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn featured_selection_uses_jisho_results_in_a_stable_daily_order() {
        let words = vec![
            Word::new("鳥", "とり", "bird", "Noun"),
            Word::new("走る", "はしる", "to run", "Verb"),
            Word::new("鳥", "とり", "bird", "Noun"),
        ];
        let select = |words| {
            featured_words(20_000, |query, page| {
                assert!(query.starts_with("#jlpt-n"));
                assert!((1..=8).contains(&page));
                Ok(words)
            })
            .unwrap()
            .into_iter()
            .map(|(word, _)| word)
            .collect::<Vec<_>>()
        };
        let first = select(words.clone());
        assert_eq!(first.len(), 2);
        assert_eq!(first, select(words.into_iter().rev().collect()));
    }

    #[test]
    fn jlpt_uses_easiest_available_level() {
        for (tags, expected) in [
            (vec!["jlpt-n1", "jlpt-n5"], "N5"),
            (vec!["jlpt-n5", "jlpt-n1"], "N5"),
            (vec!["jlpt-n2", "jlpt-n3"], "N3"),
            (vec!["jlpt-n4"], "N4"),
            (vec!["unknown", "jlpt-n9", "jlpt-n2"], "N2"),
            (vec!["unknown"], ""),
            (vec![], ""),
        ] {
            let response = serde_json::json!({"data": [{
                "jlpt": tags,
                "japanese": [{"word": "行く", "reading": "いく"}],
                "senses": [{
                    "english_definitions": ["to go"],
                    "parts_of_speech": ["Godan verb - Iku/Yuku special class"]
                }]
            }]});
            let words = parse(serde_json::from_value(response).unwrap(), "行く");
            assert_eq!(words[0].jlpt, expected);
        }
    }

    #[test]
    fn kana_and_malformed_entries() {
        let entries=parse(serde_json::from_str(r#"{"data":[{"japanese":[{"reading":"もしもし"}],"senses":[{"parts_of_speech":["Expression"],"english_definitions":["hello"]}]},{"japanese":[],"senses":[]}]}"#).unwrap(), "もしもし");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].term, "もしもし");
    }

    #[test]
    fn online_candidate_lookup_checks_spelling_and_all_grammar_labels() {
        let response = r#"{"data":[{"japanese":[{"word":"食べる","reading":"たべる"}],"senses":[{"parts_of_speech":["Expression"],"english_definitions":["eat"]},{"parts_of_speech":["Ichidan verb","Transitive verb"],"english_definitions":["to eat"]}]},{"japanese":[{"word":"食べる物","reading":"たべるもの"}],"senses":[{"parts_of_speech":["Ichidan verb"],"english_definitions":["unrelated"]}]}]}"#;
        let mut words = Vec::new();
        online_deinflection(&mut words, "食べました", |base| {
            Ok(if base == "食べる" {
                parse(serde_json::from_str(response).unwrap(), base)
            } else {
                Vec::new()
            })
        });
        assert_eq!(words.len(), 1);
        assert!(verified_match(&words[0], "食べました"));
        assert!(words[0].transitive());
        let restored: Word =
            serde_json::from_str(&serde_json::to_string(&words[0]).unwrap()).unwrap();
        assert_eq!(restored, words[0]);
        let details = reference::Details::new(restored);
        assert!(!details.conjugation.is_empty());
        if !reference::available() {
            assert!(details.kanji.is_empty());
            assert_eq!(details.entry.senses[0].meaning, "eat");
            assert!(reference::local_matches("食べる").is_empty());
            assert!(reference::deinflected_matches("食べました").is_empty());
        }
        for (label, expected) in [
            ("Godan verb with 'tsu' ending", "v5t"),
            ("Godan verb with ru ending", "v5r"),
            ("Godan verb - Iku/Yuku special class", "v5k-s"),
        ] {
            assert_eq!(pos_tag(label), expected);
        }
    }
    #[test]
    #[ignore = "requires Jisho network access"]
    fn live() {
        let words = lookup("猫").unwrap();
        assert!(
            words
                .iter()
                .any(|w| w.term == "猫" && w.meanings[0].contains("cat"))
        );
        let mut inflected = lookup("食べました").unwrap();
        online_deinflection(&mut inflected, "食べました", lookup);
        assert!(
            inflected
                .iter()
                .any(|word| word.term == "食べる" && verified_match(word, "食べました"))
        );
    }
}

