//! Rank readings of an already linked word, without changing token boundaries.
use super::*;
use serde::Serialize;
use std::collections::BTreeMap;

#[cfg(test)]
mod training;

#[derive(Deserialize, Serialize)]
struct Classifier {
    labels: Vec<String>,
    // Multinomial logistic regression coefficients in thousandths.
    weights: BTreeMap<String, Vec<i16>>,
}

type Models = BTreeMap<String, Classifier>;
static MODELS: LazyLock<Models> = LazyLock::new(|| {
    let bytes = include_bytes!("../../../assets/reading-model.json.gz");
    serde_json::from_reader(flate2::read::GzDecoder::new(&bytes[..]))
        .expect("bundled reading classifiers")
});

// Features are computed from the original spelling, so inference never
// depends on the training corpus's token boundaries or gold POS tags.
fn features(term: &str, surface: &str, before: &str, after: &str) -> Vec<String> {
    let mut keys = vec![String::new()];
    let mut side = |prefix: char, chars: &mut dyn Iterator<Item = char>| {
        let mut edge = String::new();
        let mut script = 'B';
        for (i, ch) in chars
            .take(8)
            .take_while(|c| c.is_alphanumeric() || *c == '々')
            .enumerate()
        {
            if i == 0 {
                script = if context::numeral(ch) {
                    'N'
                } else if ch.is_kanji() {
                    'K'
                } else if ch.is_hiragana() {
                    'H'
                } else {
                    'A'
                };
            }
            if i < 3 {
                edge.push(if ch.is_numeric() { '0' } else { ch });
                keys.push(format!("{prefix}{edge}"));
            }
            if ch.is_kanji() {
                keys.push(format!("{prefix}:{ch}"));
            }
        }
        keys.push(format!("{prefix}/{script}"));
    };
    let left = before.rsplit_once(surface).map_or(before, |(_, tail)| tail);
    let left = left.rsplit_once(term).map_or(left, |(_, tail)| tail);
    let right = after.split_once(surface).map_or(after, |(head, _)| head);
    let right = right.split_once(term).map_or(right, |(head, _)| head);
    side('L', &mut left.chars().rev());
    side('R', &mut right.chars());
    if term == "行っ" {
        for ch in left
            .chars()
            .rev()
            .take(12)
            .take_while(|c| c.is_alphanumeric())
        {
            if matches!(ch, 'を' | 'へ' | 'に' | 'で' | 'も' | 'は') {
                keys.push(format!("case:{ch}"));
            }
        }
    }
    keys.sort_unstable();
    keys.dedup();
    keys
}

impl Classifier {
    fn scores(&self, term: &str, surface: &str, before: &str, after: &str) -> Vec<i32> {
        let mut scores = vec![0; self.labels.len()];
        for key in features(term, surface, before, after) {
            if let Some(weights) = self.weights.get(&key) {
                for (score, weight) in scores.iter_mut().zip(weights) {
                    *score += i32::from(*weight);
                }
            }
        }
        scores
    }
}

pub(crate) struct Advice {
    pub alternatives: Vec<Word>,
    // Relative softmax support for the selected kana, not a calibrated
    // probability of correctness. None means the decision was rule-based.
    pub support: Option<u8>,
}

pub(crate) fn action_support(before: &str) -> u8 {
    let model = &MODELS["行っ"];
    let scores = model.scores("行っ", "行っ", before, "");
    let action = model.labels.iter().position(|s| s == "おこなう").unwrap();
    let diff = scores[1 - action] - scores[action];
    (100. / (1. + (diff as f32 / 1000.).exp())).round() as u8
}

// Only consider other attested readings of the same spelling. Rebuild the
// entry so the gloss and sense restrictions follow the selected reading.
fn alternate(word: &Word, kana: &str, before: &str, after: &str) -> Option<Word> {
    let mut entry = find(&word.term, kana, "")?;
    sentence::prioritize_senses(&mut entry, &word.term, kana, before, after);
    entry.as_word(&word.term, kana)
}

fn pos_compatible(word: &Word, before: &str, after: &str) -> bool {
    let standalone = word
        .pos
        .iter()
        .any(|p| !matches!(p.as_str(), "ctr" | "pref" | "n-pref" | "suf" | "n-suf"));
    if standalone {
        return true;
    }
    let has = |tags: &[&str]| word.pos.iter().any(|p| tags.contains(&p.as_str()));
    if has(&["ctr"]) && !before.ends_with(context::numeral) {
        return false;
    }
    if has(&["pref", "n-pref"]) && !after.starts_with(|c: char| c.is_kanji() || c.is_katakana()) {
        return false;
    }
    if has(&["suf", "n-suf"])
        && !before.ends_with(|c: char| c.is_kanji() || c.is_katakana() || context::numeral(c))
    {
        return false;
    }
    true
}

pub(crate) fn rank(word: &mut Word, surface: &str, before: &str, after: &str) -> Option<Advice> {
    if !surface.chars().any(|c| c.is_kanji()) {
        return None;
    }
    // 行っ is a choice between two lemmas, not two pronunciations of
    // the same lemma. Preserve the morphology resolver's decision.
    if surface.starts_with("行っ") && matches!(word.term.as_str(), "行く" | "行う") {
        let other = if word.term == "行く" {
            "行う"
        } else {
            "行く"
        };
        let alt = deinflected_matches(surface)
            .into_iter()
            .find(|w| w.term == other)?;
        let action = action_support(before);
        return Some(Advice {
            alternatives: vec![alt],
            support: Some(if word.term == "行う" {
                action
            } else {
                100 - action
            }),
        });
    }
    let model = MODELS.get(&word.term)?;
    if surface != word.term && word.inflection.is_none() {
        return None;
    }
    let scores = model.scores(&word.term, surface, before, after);
    let mut order: Vec<_> = (0..scores.len()).collect();
    order.sort_by_key(|&i| -scores[i]);
    let mut options = Vec::new();
    let inflected = word
        .inflection
        .is_some()
        .then(|| deinflected_matches(surface));
    for &i in &order {
        let kana = &model.labels[i];
        if *kana == word.reading {
            continue;
        }
        let alt = match &inflected {
            Some(forms) => forms
                .iter()
                .find(|w| w.term == word.term && w.reading == *kana)
                .cloned(),
            None => alternate(word, kana, before, after),
        };
        if let Some(alt) = alt {
            options.push(alt);
        }
    }
    if options.is_empty() {
        return None;
    }
    let top = order[0];
    let weight = |i: usize| ((scores[i] - scores[top]) as f32 / 1000.).exp();
    let norm: f32 = order.iter().map(|&i| weight(i)).sum();
    let hint = context::reading(&word.term, before, after);
    // Leave explicit readings (dates, counters, strong semantic cues)
    // and unsupported forms alone. A weak vote keeps the dictionary prior.
    // Don't infer a pronunciation from punctuation alone, or flip between
    // two conventional variants of 日本 just because of a following particle.
    let ruled = !hint.is_empty()
        || counters::preferred(surface, before, after).is_some()
        || matches!(word.term.as_str(), "日本" | "言う")
        || (!before.ends_with(char::is_alphanumeric) && !after.starts_with(char::is_alphanumeric));
    if !ruled
        && model.labels.contains(&word.reading)
        && scores[top] - scores[order[1]] >= 1100
        && options[0].reading == model.labels[top]
        && pos_compatible(&options[0], before, after)
    {
        std::mem::swap(word, &mut options[0]);
        context::prioritize_gloss(word, before, after);
    }
    let support = if ruled {
        None
    } else {
        model
            .labels
            .iter()
            .position(|x| *x == word.reading)
            .map(|i| (100. * weight(i) / norm).round() as u8)
    };
    Some(Advice {
        alternatives: options,
        support,
    })
}
