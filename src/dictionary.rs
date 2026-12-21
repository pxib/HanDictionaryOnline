use crate::data::Word;
use percent_encoding::{NON_ALPHANUMERIC, utf8_percent_encode};
use serde::Deserialize;
use std::{sync::mpsc, thread, time::Duration};
use unicode_normalization::UnicodeNormalization;
use wana_kana::ConvertJapanese;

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
    let query = normalize(&if query.is_ascii() {
        query.to_hiragana()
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
                meanings,
                common: entry.is_common,
                inflection: None,
                jlpt: entry
                    .jlpt
                    .first()
                    .map(|s| s.trim_start_matches("jlpt-").to_uppercase())
                    .unwrap_or_default(),
            })
        })
        .collect()
}

fn lookup(query: &str) -> Result<Vec<Word>, ureq::Error> {
    let url = format!(
        "https://jisho.org/api/v1/search/words?keyword={}",
        utf8_percent_encode(query, NON_ALPHANUMERIC)
    );
    let response = ureq::get(&url)
        .config()
        .timeout_global(Some(Duration::from_secs(10)))
        .build()
        .header("User-Agent", "Kotoba/0.1 (desktop dictionary)")
        .call()?
        .body_mut()
        .read_json()?;
    Ok(parse(response, query))
}

pub type Pending = mpsc::Receiver<Result<(Vec<Word>, bool), String>>;

pub fn search(query: String, ctx: egui::Context) -> Pending {
    let (send, receive) = mpsc::channel();
    thread::spawn(move || {
        let local = crate::reference::deinflected_matches(&query);
        if !local.is_empty() {
            if send.send(Ok((local.clone(), false))).is_err() {
                return;
            }
            ctx.request_repaint();
        }
        let result = match lookup(&query) {
            Ok(mut words) => {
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
        if send.send(result).is_ok() {
            ctx.request_repaint();
        }
    });
    receive
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn kana_and_malformed_entries() {
        let entries=parse(serde_json::from_str(r#"{"data":[{"japanese":[{"reading":"もしもし"}],"senses":[{"parts_of_speech":["Expression"],"english_definitions":["hello"]}]},{"japanese":[],"senses":[]}]}"#).unwrap(), "もしもし");
        assert_eq!(entries.len(), 1);
        assert_eq!(entries[0].term, "もしもし");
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
    }
}
