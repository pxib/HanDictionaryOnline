mod context;
mod counters;
pub(crate) mod readings;
pub(crate) use counters::counter_reading;

use super::*;
use std::ops::Range;
use wana_kana::IsJapaneseChar;

pub(super) fn sentence_exact(
    text: &str,
    sentence: &str,
    before: &str,
    after: &str,
) -> Option<Word> {
    exact(text, sentence, before, after, None).map(|candidate| candidate.word)
}

pub(super) fn prioritize_senses(
    entry: &mut Entry,
    term: &str,
    reading: &str,
    before: &str,
    after: &str,
) {
    if term == "中"
        && reading == "ちゅう"
        && (before.ends_with(|c: char| c.is_kanji() || c.is_katakana()) || after.starts_with('に'))
    {
        let during = after.starts_with('に');
        entry.senses.sort_by_key(|sense| {
            let suffix = sense.pos.iter().any(|pos| pos == "suf");
            let matched = during && sense.examples.iter().any(|[ja, _, _]| ja.contains("中に"));
            (!suffix, !matched)
        });
    } else if term == "日" && reading == "にち" && before.ends_with(context::numeral) {
        entry.senses.sort_by_key(|sense| {
            !sense
                .pos
                .iter()
                .any(|pos| matches!(pos.as_str(), "suf" | "ctr"))
        });
    } else if entry
        .forms
        .first()
        .is_some_and(|[_, primary]| primary != reading)
        && !(term == "十" && reading == "とお")
    {
        entry.senses.sort_by_key(|sense| sense.readings.is_empty());
    }
}

struct Candidate {
    word: Word,
    cost: u32,
}

fn exact(
    text: &str,
    sentence: &str,
    before: &str,
    after: &str,
    head: Option<&crate::morphology::Token>,
) -> Option<Candidate> {
    let follows_number = before.ends_with(context::numeral);
    let length = text.chars().count();
    let mut entries = records::<Entry>(text);
    let preferred = context::reading(text, before, after);
    let counter = counters::preferred(text, before, after);
    if entries.is_empty() && counter.is_some() {
        return counters::fallback(text).map(|word| Candidate { word, cost: 10 });
    }
    let compound = (preferred.is_empty() && entries.len() > 1 && length >= 2)
        .then(|| compound_reading(text, after, &entries))
        .flatten();
    let preferred = counter
        .as_deref()
        .or(compound.as_deref())
        .unwrap_or(preferred);
    let all_hiragana = text.chars().all(|c| c.is_hiragana());
    let volitional_aux = head.is_some_and(|t| t.pos == "AUX" && t.lemma == "う")
        && !after.starts_with(['に', 'な', 'だ', 'で']);
    // The index includes aliases for words normally written in kana.
    // A reverse lookup can also match an incidental reading of unrelated kanji.
    let direct = entries.len();
    // Katakana spellings such as リンゴ can be indexed with a hiragana
    // reading. Don't fold a particle and the start of a name together.
    let katakana =
        (length >= 2 && text.chars().all(|c| c.is_katakana())).then(|| text.to_hiragana());
    if length >= 2 && text.chars().all(|c| c.is_hiragana()) {
        for key in records::<Vec<String>>(&format!("@{text}"))
            .into_iter()
            .flatten()
        {
            // Symbol names (e.g. のま for 々) are valid search queries, but
            // only the written symbol should link to them in running text.
            if key != text && key.chars().any(|ch| ch.is_kanji() || ch.is_kana()) {
                entries.extend(records::<Entry>(&key));
            }
        }
    }
    entries
        .into_iter()
        .enumerate()
        .rev()
        .filter_map(|(index, mut entry)| {
            if all_hiragana
                && !entry.common
                && entry
                    .forms
                    .first()
                    .is_some_and(|[t, _]| t.chars().any(|c| c.is_katakana()))
            {
                return None;
            }
            let [term, reading] = entry
                .forms
                .iter()
                .filter(|[term, reading]| {
                    term == text || reading == text || katakana.as_ref() == Some(reading)
                })
                // Some readings share an entry but have different senses.
                // Prefer the contextual reading before restricting the senses.
                .min_by_key(|[_, reading]| reading != preferred)?
                .clone();
            entry.restrict(&term, &reading);
            // Show the sense specific to the contextual reading first.
            // For the activity suffix 中, use the following particle to
            // distinguish examples of duration from those of quantity.
            if reading == preferred {
                prioritize_senses(&mut entry, &term, &reading, before, after);
            }
            let example_matches = entry
                .senses
                .iter()
                .any(|sense| sense.examples.iter().any(|[ja, _, _]| ja == sentence));
            let primary = entry.forms.first().is_some_and(|form| form[0] == text);
            let word = entry.as_word(&term, &reading)?;
            Some((example_matches, primary, index < direct, word))
        })
        .max_by_key(|(example_matches, primary, direct, word)| {
            let counter = word.pos.iter().any(|pos| pos == "ctr");
            let standalone = word
                .pos
                .iter()
                .any(|pos| !matches!(pos.as_str(), "pref" | "suf" | "n-pref" | "n-suf" | "ctr"));
            let aux_match = volitional_aux
                && word
                    .pos
                    .iter()
                    .any(|pos| matches!(pos.as_str(), "aux" | "aux-v" | "aux-adj"));
            (
                word.reading == preferred,
                *example_matches,
                length == 1 && word.pos.iter().any(|pos| pos == "prt"),
                aux_match,
                word.common,
                matches!(
                    (text, word.term.as_str()),
                    ("わたし", "私") | ("いる", "居る") | ("する", "為る")
                ) || (text == "こと"
                    && after.starts_with(['が', 'を', 'に', 'は'])
                    && word.term == "事")
                    || (text == "ない"
                        && before.ends_with(['の', 'が', 'は'])
                        && word.term == "無い"),
                *direct,
                if follows_number { counter } else { standalone },
                *primary,
                word.term == text,
            )
        })
        .map(|(example, _, direct, word)| {
            let cost = if example || word.reading == preferred {
                5
            } else {
                10 + 4 * u32::from(!word.common) + 6 * u32::from(!direct)
            };
            Candidate { word, cost }
        })
}

// In XのY, a dictionary compound XY can supply evidence for X. Check both
// readings so an unrelated compound or sound change can't force a split.
fn compound_reading(text: &str, after: &str, entries: &[Entry]) -> Option<String> {
    let rest = after.strip_prefix('の')?;
    let noun: String = rest
        .chars()
        .take(5)
        .take_while(|ch| ch.is_kanji())
        .collect();
    if noun.is_empty() || noun.chars().count() > 4 || !text.chars().all(|c| c.is_kanji()) {
        return None;
    }
    for sound in readings_for(&format!("{text}{noun}")) {
        for [term, reading] in entries.iter().flat_map(|e| &e.forms) {
            if term == text
                && let Some(tail) = sound.strip_prefix(reading)
                && readings_for(&noun).any(|suffix| suffix == tail)
            {
                return Some(reading.clone());
            }
        }
    }
    None
}

fn sentence_inflected(text: &str, before: &str, after: &str, lemma: Option<&str>) -> Option<Word> {
    let all = deinflected_matches(text);
    let mut candidates: Vec<_> = all.iter().filter(|w| w.common).cloned().collect();
    if candidates.is_empty() {
        let has_kanji = text.chars().any(|c| c.is_kanji() || c == '々');
        candidates = all
            .into_iter()
            .filter(|w| {
                lemma == Some(w.term.as_str())
                    || (has_kanji
                        && w.term.chars().any(|c| c.is_kanji() || c == '々')
                        && !w.pos.iter().any(|p| p == "exp"))
            })
            .collect();
    }
    if candidates.len() < 2 {
        return candidates.into_iter().next();
    }
    // Deconjugation sorts ties alphabetically. Use the preceding particle
    // for transitivity and break remaining ties by dictionary reading order.
    candidates.into_iter().min_by_key(|word| {
        let preferred = match word.term.as_str() {
            // Use the resolved short-unit lemma for the entire inflection.
            // Both candidates must still pass dictionary deconjugation.
            "行く" | "行う" => {
                let action = match lemma {
                    Some("行う") => true,
                    Some("行く") => false,
                    _ => before.ends_with('を'),
                };
                Some((word.term == "行う") == action)
            }
            // 開けた can also be generated as a potential form of 開く.
            // Let the transitive verb 開ける take its own object first.
            "開く" if text.starts_with("開け") => None,
            "為る" if word.reading == "する" => Some(true),
            "居る" if word.reading == "いる" => Some(true),
            "来る" if word.reading == "くる" && before.ends_with(['て', 'で']) => Some(true),
            other => {
                let hint = context::predicate(other, before, after);
                (!hint.is_empty()).then_some(word.reading == hint)
            }
        };
        let entries = records::<Entry>(&word.term);
        let primary_term = entries.iter().any(|e| {
            e.forms
                .first()
                .is_some_and(|[term, reading]| term == &word.term && reading == &word.reading)
        });
        let primary_reading = primary_term
            || entries.iter().any(|e| {
                e.forms
                    .first()
                    .is_some_and(|[_, reading]| reading == &word.reading)
            });
        (
            match preferred {
                Some(true) => 0,
                None => 1,
                Some(false) => 2,
            },
            lemma != Some(word.term.as_str()),
            !primary_term,
            !primary_reading,
        )
    })
}

fn candidate(
    text: &str,
    sentence: &str,
    before: &str,
    after: &str,
    head: Option<&crate::morphology::Token>,
    exact_head: Option<&crate::morphology::Token>,
) -> Option<Candidate> {
    let lemma = head
        .filter(|t| matches!(t.pos, "VERB" | "ADJ" | "AUX"))
        .map(|t| t.lemma.as_str());
    // These dictionary expressions contain a separate particle in running text.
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
        && after.trim_start().starts_with(char::is_alphanumeric))
        || (text == "分の" && (context::portion(before) || before.ends_with(context::numeral)))
        || (text == "何で"
            && (after.starts_with('す')
                || after.starts_with("した")
                || after.starts_with("しょう")))
        || (text.starts_with('と') && text != "と" && before.ends_with(['」', '』']))
    {
        return None;
    }
    // JMdict lists the past greeting with ございました written in kana.
    if is_polite_thanks_kanji(text) {
        return exact("ありがとうございました", sentence, before, after, None);
    }
    if text == "でした" && before.ends_with("ません") {
        return exact("です", sentence, before, after, None);
    }
    let exact = exact(text, sentence, before, after, exact_head);
    // Auxiliary forms have unrelated dictionary homophones. Prefer a verified
    // conjugation here, and for uncommon headwords such as 食べられる.
    let auxiliary = (text == "して"
        && (before.ends_with('を') || after.starts_with(['い', 'く', 'み', 'も'])))
        || (matches!(text, "きた" | "きて" | "きました") && before.ends_with(['て', 'で']))
        || (matches!(text, "います" | "いた" | "いない" | "いました")
            && before.ends_with(['て', 'で', 'が', 'に', 'は', 'も']));
    // A ます stem can have a separate noun entry (現れ, 立ち, ...).
    // Look for a predicate after a particle at a clause boundary.
    let stem = after.starts_with("ながら")
        || (after.starts_with(['、', ','])
            && (before.ends_with(['が', 'を', 'へ', 'に', 'は'])
                || before.ends_with("より")
                || before.ends_with("から")))
        || exact_head.is_some_and(|t| t.pos == "VERB" && t.lemma != text);
    let prefer_inflection = auxiliary || exact.as_ref().is_none_or(|c| !c.word.common);
    if text.chars().nth(1).is_some()
        && text.ends_with(|ch: char| ch.is_hiragana())
        && (prefer_inflection || stem)
        && let Some(word) = sentence_inflected(text, before, after, lemma)
        && (prefer_inflection || is_continuative(&word))
    {
        // A secondary adjectival sense can make a noun plus the case
        // particle に look like an adverbial inflection (神に仕える).
        if word.pos.first().is_some_and(|pos| pos == "n")
            && text.strip_suffix('に') == Some(word.term.as_str())
        {
            return exact;
        }
        // A nominalizing の before a case particle is not a sentence-final ending (あるのを).
        if text.ends_with('の')
            && after.starts_with(['を', 'が', 'は', 'に', 'で', 'も', 'へ', 'と'])
            && word.inflection.is_some()
        {
            return exact;
        }
        return Some(Candidate {
            cost: if word.common { 10 } else { 14 },
            word,
        });
    }
    exact
}

fn is_continuative(word: &Word) -> bool {
    word.inflection.as_ref().is_some_and(|form| {
        form.analyses
            .iter()
            .any(|analysis| analysis.label == "ます stem" || analysis.label.ends_with(" · ます stem"))
    })
}

// Preserve links to the head verb and its auxiliaries. Only stop extending
// a span once its shorter form has itself been verified by the dictionary.
fn construction_boundary(text: &str, after: &str, word: &Word) -> bool {
    if (text == "こと" && after.starts_with("があ"))
        || (text == "中" && word.reading == "ちゅう" && after.starts_with('に'))
        || (text == "何時" && context::clock_question(after))
        || (after.starts_with("ながら") && is_continuative(word))
        || (text.ends_with('ず') && after.starts_with('に') && word.inflection.is_some())
        || (["です", "でした", "でしょう"]
            .iter()
            .any(|ending| after.starts_with(ending))
            && !text.ends_with("ません"))
        || after
            .strip_prefix('と')
            .is_some_and(|rest| rest.starts_with(['思', '言', '考', '聞', '感']))
    {
        return true;
    }
    if word.pos.iter().any(|pos| pos.starts_with('v'))
        && ["ことが", "ことに", "ように", "まま"]
            .iter()
            .any(|next| after.starts_with(next))
    {
        return true;
    }
    if !text.ends_with(['て', 'で', 'ば']) {
        return false;
    }
    let rest = after
        .strip_prefix('も')
        .filter(|_| !after.starts_with("もら"))
        .unwrap_or(after);
    [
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
    ]
    .iter()
    .any(|stem| rest.starts_with(stem))
        && word.inflection.as_ref().is_some_and(|form| {
            form.analyses.iter().any(|analysis| {
                analysis.label.ends_with("Te-form") || analysis.label.ends_with("Conditional")
            })
        })
}

fn token_cost(candidate: &Candidate, text: &str, before: &str) -> u32 {
    let word = &candidate.word;
    let single = text.chars().nth(1).is_none();
    let attached =
        before.ends_with(|ch: char| ch.is_alphanumeric() || matches!(ch, '々' | '」' | '』'));
    if is_common_particle(text) && word.pos.iter().any(|pos| pos == "prt") {
        return if attached { 3 } else { 16 };
    }
    let mut cost = candidate.cost;
    // Avoid breaking a compound to start a different expression at its
    // final kanji (e.g. 人 + 気のない in 人気のない).
    if before.ends_with(|ch: char| ch.is_kanji()) && text.starts_with(|ch: char| ch.is_kanji()) {
        cost += 4;
    }
    // A single leftover kana and an incidental homophone are weaker than
    // a complete lexical match. A particle plus that match can then win.
    if single {
        cost += if text.starts_with(|ch: char| ch.is_kana()) {
            7
        } else {
            2
        };
    } else if attached
        && !(text.starts_with('に')
            && word.term.starts_with('に')
            && word.pos.iter().any(|pos| pos == "exp"))
        && text.starts_with(['に', 'が', 'を', 'へ', 'で', 'と', 'は', 'も', 'の'])
        && text.chars().all(|ch| ch.is_kana())
        && word.term != text
    {
        cost += 4;
    }
    cost
}

#[derive(Default)]
struct Step {
    cost: u32,
    end: usize,
    word: Option<Word>,
}

/// Minimize total cost over the whole sentence. Each step points to the best
/// suffix at its end, so no local match can commit the rest to a bad split.
/// Dictionary access uses byte slices, while the UI expects character offsets.
pub fn sentence_words(
    sentence: &str,
    tokens: &[crate::morphology::Token],
) -> Vec<(Range<usize>, Word)> {
    if !available() {
        return Vec::new();
    }
    const MAX_WORD: usize = 12;
    const UNKNOWN: u32 = 32;
    let chars: Vec<_> = sentence.chars().collect();
    let offsets: Vec<_> = sentence
        .char_indices()
        .map(|(i, _)| i)
        .chain([sentence.len()])
        .collect();
    let is_aux_zu = |t: &crate::morphology::Token| {
        t.pos == "AUX" && &sentence[offsets[t.range.start]..offsets[t.range.end]] == "ず"
    };
    // A short unit can belong to a longer dictionary link (食べ + まし + た).
    // Penalize cutting through a unit, but allow any number of whole units.
    // Unknown runs, counters and verified construction boundaries still use
    // the dictionary's normal rules. Empty predictions give the original path.
    let mut cuts = vec![false; chars.len() + 1];
    let mut heads = vec![None; chars.len()];
    for (i, token) in tokens.iter().enumerate() {
        // Short-unit corpora can group the suffix of a counter with what
        // follows (一 + 分間). Keep the dictionary reading of 一分 intact.
        // The negative auxiliary ず cannot follow a particle (e.g. mis-split のみ + ず).
        if token.pos == "NUM"
            || (token.range.start > 0 && context::numeral(chars[token.range.start - 1]))
            || (token.pos == "ADP" && tokens.get(i + 1).is_some_and(is_aux_zu))
            || (is_aux_zu(token) && i > 0 && tokens[i - 1].pos == "ADP")
        {
            continue;
        }
        heads[token.range.start] = Some(token);
        cuts[token.range.start + 1..token.range.end].fill(true);
    }
    let mut path: Vec<_> = (0..=chars.len()).map(|_| Step::default()).collect();
    let digit = is_decimal_digit;
    let japanese = |ch: char| (ch.is_kana() && ch != '・') || ch.is_kanji() || ch == '々';
    let katakana = |ch: char| ch.is_katakana() && ch != '・';
    let mut start = chars.len();
    while start > 0 {
        start -= 1;
        // Counters use full-width digits in JMdict. Skip the entire run when
        // it has no match, so a suffix of a number cannot become a counter.
        if digit(chars[start]) {
            let end = start + 1;
            while start > 0 && digit(chars[start - 1]) {
                start -= 1;
            }
            // In ３分の１ and ３人前 the next kanji belongs to the
            // fraction or serving count, not a minute or person counter.
            let rest = &sentence[offsets[end]..];
            if end - start <= 3 {
                let fullwidth_digits: String = chars[start..end]
                    .iter()
                    .map(|&ch| {
                        if ch.is_ascii_digit() {
                            char::from_u32(ch as u32 + 0xfee0).unwrap()
                        } else {
                            ch
                        }
                    })
                    .collect();
                if let Some(unit) = ["時間", "か月", "ヶ月", "ヵ月", "カ月"]
                    .into_iter()
                    .find(|u| rest.starts_with(u))
                {
                    let unit_end = end + unit.chars().count();
                    let key = format!("{fullwidth_digits}{unit}");
                    if let Some(word) = sentence_exact(
                        &key,
                        sentence,
                        &sentence[..offsets[start]],
                        &sentence[offsets[unit_end]..],
                    ) {
                        path[start] = Step {
                            cost: path[unit_end].cost,
                            end: unit_end,
                            word: Some(word),
                        };
                        continue;
                    }
                }
                if chars.get(end).is_some_and(|ch| ch.is_kanji())
                    && !rest.starts_with("人前")
                    && !rest
                        .strip_prefix("分の")
                        .is_some_and(|tail| tail.starts_with(context::numeral))
                {
                    let key = format!("{fullwidth_digits}{}", chars[end]);
                    if let Some(word) = sentence_exact(
                        &key,
                        sentence,
                        &sentence[..offsets[start]],
                        &sentence[offsets[end + 1]..],
                    ) {
                        path[start] = Step {
                            cost: path[end + 1].cost,
                            end: end + 1,
                            word: Some(word),
                        };
                        continue;
                    }
                }
            }
            path[start] = Step {
                cost: path[end].cost,
                end,
                word: None,
            };
            continue;
        }
        let before = &sentence[..offsets[start]];
        let count = chars[start..]
            .iter()
            .take(MAX_WORD)
            .take_while(|&&ch| japanese(ch))
            .count();
        let mut best = Step {
            cost: path[start + 1].cost + if count == 0 { 0 } else { UNKNOWN },
            end: start + 1,
            word: None,
        };
        // Preserve an unknown name as one gap rather than linking pieces
        // to unrelated homophones. A whole dictionary match still wins.
        if katakana(chars[start]) && (start == 0 || !katakana(chars[start - 1])) {
            let run = chars[start..]
                .iter()
                .take_while(|&&ch| katakana(ch))
                .count();
            if run > 1 {
                best.end = start + run;
                best.cost = path[best.end].cost + 16;
            }
        }
        for end in start + 1..=start + count {
            let text = &sentence[offsets[start]..offsets[end]];
            let after = &sentence[offsets[end]..];
            let exact_head = heads[start].filter(|t| t.range.end == end);
            let Some(candidate) = candidate(text, sentence, before, after, heads[start], exact_head)
            else {
                continue;
            };
            let split = construction_boundary(text, after, &candidate.word);
            let mut cost = token_cost(&candidate, text, before);
            let cut_penalty = (u32::from(cuts[start]) + u32::from(cuts[end])) * 6;
            if cut_penalty > 0 {
                cost += cut_penalty;
            } else if let Some(head) = heads[start]
                && (head.range.end == end
                    || (matches!(head.pos, "VERB" | "ADJ") && candidate.word.inflection.is_some()))
                && (head.lemma == candidate.word.term || head.lemma == candidate.word.reading)
            {
                // A matching lemma favours a complete word. Keep the minimum
                // particle cost so splitting off も in いつも isn't free.
                cost = cost.saturating_sub(3).max(3);
            }
            cost += path[end].cost;
            if cost <= best.cost {
                best = Step {
                    cost,
                    end,
                    word: Some(candidate.word),
                };
            }
            if split {
                break;
            }
        }
        path[start] = best;
    }
    let mut words = Vec::new();
    start = 0;
    while start < chars.len() {
        let step = &mut path[start];
        if let Some(mut word) = step.word.take() {
            context::prioritize_gloss(
                &mut word,
                &sentence[..offsets[start]],
                &sentence[offsets[step.end]..],
            );
            words.push((start..step.end, word));
        }
        start = step.end;
    }
    words
}
