//! Rank real alternatives within a skill. Keep ambiguity checks independent
//! of ranking: even a very close match must never be another known answer.
use super::*;
use rand::Rng;
use std::collections::BTreeMap;

struct Candidate {
    label: String,
    keys: Vec<String>,
    score: i32,
}

pub(super) struct Pool<'a> {
    groups: BTreeMap<Skill, Vec<(&'a Target<'a>, bool)>>,
    spellings: HashMap<&'a str, Vec<&'a Word>>,
    sounds: HashMap<String, Vec<&'a Word>>,
}

fn glosses(label: &str) -> impl Iterator<Item = String> + '_ {
    label
        .split([',', ';', '/', '(', ')'])
        .flat_map(|s| s.split(" or "))
        .filter_map(|part| {
            let lower = part.to_lowercase();
            let mut words = lower
                .split(|c: char| !c.is_alphanumeric())
                .filter(|s| !s.is_empty());
            let first = words.next()?;
            let mut key = String::new();
            if !matches!(first, "a" | "an" | "the" | "to") {
                key.push_str(first);
            }
            for word in words {
                if !key.is_empty() {
                    key.push(' ');
                }
                key.push_str(word);
            }
            (!key.is_empty()).then_some(key)
        })
}

fn kind(word: &Word) -> &str {
    let tag = word.pos.first().map(String::as_str).unwrap_or(&word.kind);
    let tag = crate::dictionary::pos_tag(tag);
    if tag.starts_with('v') || tag.contains(" verb") {
        "verb"
    } else if tag.starts_with("adj") {
        "adj"
    } else if tag == "n" || tag.starts_with("n-") || tag.contains("noun") {
        "noun"
    } else if tag.starts_with("adv") {
        "adv"
    } else if tag == "exp" {
        "exp"
    } else {
        &word.kind
    }
}

fn similar_length(a: &str, b: &str) -> i32 {
    12 - 3 * a.chars().count().abs_diff(b.chars().count()).min(4) as i32
}

fn sound_score(a: &str, b: &str) -> i32 {
    let prefix = a.chars().zip(b.chars()).take_while(|(a, b)| a == b).count();
    let suffix = a
        .chars()
        .rev()
        .zip(b.chars().rev())
        .take_while(|(a, b)| a == b)
        .count();
    similar_length(a, b)
        + 7 * (prefix.min(2) + suffix.min(2)) as i32
        + 7 * i32::from(crate::pitch::mora_count(a) == crate::pitch::mora_count(b))
}

fn visual_score(a: &Kanji, b: &Kanji) -> i32 {
    24 * i32::from(a.radical.is_some() && a.radical == b.radical) + 18
        - 3 * i32::from(a.strokes.abs_diff(b.strokes).min(6))
}

impl<'a> Pool<'a> {
    pub fn new(active: &'a [Target<'a>], fallback: &'a [Target<'a>]) -> Self {
        let mut groups = BTreeMap::<_, Vec<_>>::new();
        let mut spellings = HashMap::<_, Vec<_>>::new();
        let mut sounds = HashMap::<_, Vec<_>>::new();
        let mut seen = HashSet::new();
        for (items, local) in [(active, true), (fallback, false)] {
            for t in items.iter().filter(|t| t.example.is_none()) {
                if t.skill == Skill::Meaning {
                    spellings
                        .entry(t.word.term.as_str())
                        .or_default()
                        .push(t.word);
                    sounds
                        .entry(clean_reading(spoken(t.word)))
                        .or_default()
                        .push(t.word);
                }
                if seen.insert((t.skill, &t.id)) {
                    groups.entry(t.skill).or_default().push((t, local));
                }
            }
        }
        for group in groups.values_mut() {
            group.shuffle(&mut rand::rng());
        }
        Self {
            groups,
            spellings,
            sounds,
        }
    }

    fn excluded(&self, t: &Target<'_>, correct: &str) -> HashSet<String> {
        let mut excluded = HashSet::new();
        match t.skill {
            Skill::Meaning | Skill::Listening => {
                let aliases = if t.skill == Skill::Listening {
                    self.sounds.get(&clean_reading(spoken(t.word)))
                } else {
                    self.spellings.get(t.word.term.as_str())
                };
                for word in aliases.into_iter().flatten() {
                    excluded.extend(word.meanings.iter().flat_map(|s| glosses(s)));
                }
            }
            Skill::Reading => {
                for w in self
                    .spellings
                    .get(t.word.term.as_str())
                    .into_iter()
                    .flatten()
                {
                    excluded.insert(clean_reading(&w.reading));
                }
                excluded.extend(
                    crate::reference::readings_for(&t.word.term).map(|s| clean_reading(&s)),
                );
                if t.word.term.chars().count() == 1
                    && let Some(k) = kanji(t.word.term.chars().next().unwrap())
                {
                    excluded.extend(k.readings().map(|s| clean_reading(s)));
                }
            }
            Skill::KanjiReading => excluded.extend(t.kanji().readings().map(|s| clean_reading(s))),
            Skill::Recognition | Skill::KanjiMeaning => {
                excluded.extend(t.kanji().meanings.iter().flat_map(|s| glosses(s)));
            }
            _ => unreachable!(),
        }
        excluded.insert(correct.to_lowercase());
        excluded
    }

    pub fn choices(&self, t: &Target<'_>, correct: &str) -> Vec<String> {
        let mut blocked = self.excluded(t, correct);
        let mut choices = vec![correct.to_owned()];
        let mut rng = rand::rng();
        let group = &self.groups[&t.skill];
        let start = rng.random_range(0..group.len());
        let mut ranked = vec![];
        let class = kind(t.word);
        let sound = clean_reading(if t.skill == Skill::KanjiReading {
            correct
        } else {
            spoken(t.word)
        });
        // Scan a randomized window on large decks instead of comparing every
        // pair. Continue past it if there are too few unambiguous options.
        for (n, &(other, local)) in group[start..].iter().chain(&group[..start]).enumerate() {
            if n >= 96 && ranked.len() >= 12 {
                break;
            }
            if t.id == other.id {
                continue;
            }
            let bonus = i32::from(local) * 16 + rng.random_range(0..10);
            let candidate = match t.skill {
                Skill::KanjiReading => {
                    let options = if t.kanji().on.iter().any(|s| s == correct) {
                        &other.kanji().on
                    } else {
                        &other.kanji().kun
                    };
                    let Some(best) = options
                        .iter()
                        .filter_map(|s| {
                            let key = clean_reading(s);
                            if key.is_empty() || blocked.contains(&key) {
                                return None;
                            }
                            let score = bonus
                                + sound_score(&sound, &key)
                                + 16 * i32::from(s.contains('.') == correct.contains('.'))
                                + 6 * i32::from(s.contains('-') == correct.contains('-'));
                            Some(Candidate {
                                label: s.clone(),
                                keys: vec![key],
                                score,
                            })
                        })
                        .max_by_key(|c| c.score)
                    else {
                        continue;
                    };
                    best
                }
                Skill::KanjiMeaning | Skill::Recognition => {
                    let label = other.answer();
                    let keys = other
                        .kanji()
                        .meanings
                        .iter()
                        .flat_map(|s| glosses(s))
                        .collect();
                    let score = bonus
                        + visual_score(t.kanji(), other.kanji())
                        + similar_length(correct, &label);
                    Candidate { label, keys, score }
                }
                _ => {
                    if t.word.term == other.word.term {
                        continue;
                    }
                    let other_sound = clean_reading(spoken(other.word));
                    if t.skill == Skill::Listening && sound == other_sound {
                        continue;
                    }
                    let label = other.answer();
                    let keys = if t.skill == Skill::Reading {
                        vec![other_sound.clone()]
                    } else {
                        glosses(&label).collect()
                    };
                    let mut score = bonus + similar_length(correct, &label);
                    if !class.is_empty() && class == kind(other.word) {
                        score += if t.skill == Skill::Reading { 10 } else { 36 };
                    }
                    if t.skill != Skill::Meaning {
                        score += sound_score(&sound, &other_sound);
                    }
                    if t.skill == Skill::Reading {
                        // The kana already visible in the question should also
                        // fit the alternatives, especially verb endings.
                        let suffix = t.word.term.trim_start_matches(|c: char| c.is_kanji());
                        if !suffix.is_empty() && label.ends_with(suffix) {
                            score += 30;
                        }
                    }
                    Candidate { label, keys, score }
                }
            };
            if !candidate.keys.is_empty() && !candidate.keys.iter().any(|k| blocked.contains(k)) {
                ranked.push(candidate);
            }
        }
        ranked.sort_unstable_by_key(|c| std::cmp::Reverse(c.score));
        for candidate in ranked {
            if candidate.keys.iter().any(|k| blocked.contains(k))
                || choices.contains(&candidate.label)
            {
                continue;
            }
            blocked.extend(candidate.keys);
            choices.push(candidate.label);
            if choices.len() == 4 {
                break;
            }
        }
        choices
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn meaning_filters_partial_aliases_and_prefers_the_same_kind() {
        let words = [
            Word::new("家", "いえ", "House, home", "Noun"),
            Word::new("住宅", "じゅうたく", "A house", "Noun"),
            Word::new("我が家", "わがや", "Home / residence", "Noun"),
            Word::new("猫", "ねこ", "Cat", "Noun"),
            Word::new("鳥", "とり", "Bird", "Noun"),
            Word::new("犬", "いぬ", "Dog", "Noun"),
            Word::new("働く", "はたらく", "To work", "Verb"),
        ];
        let active = Target::collect(words.iter());
        let pool = Pool::new(&active, &[]);
        let target = &active[0];
        let mut options = pool.choices(target, &target.answer());
        options.sort();
        assert_eq!(options, ["Bird", "Cat", "Dog", "House, home"]);
    }

    #[test]
    fn reading_options_exclude_known_aliases_and_normalized_duplicates() {
        let words = [
            Word::new("今日", "きょう", "Today", "Noun"),
            Word::new("今日", "こんにち", "These days", "Noun"),
            Word::new("甲", "コンニチ", "Test", "Noun"),
            Word::new("京", "キョウ", "Capital", "Noun"),
            Word::new("橋", "はし", "Bridge", "Noun"),
            Word::new("箸", "ハシ", "Chopsticks", "Noun"),
        ];
        let active = Target::collect(words.iter());
        let target = active.iter().find(|t| t.skill == Skill::Reading).unwrap();
        let options = Pool::new(&active, &[]).choices(target, &target.answer());
        assert_eq!(options.len(), 2);
        assert_eq!(clean_reading(&options[1]), "はし");
    }

    #[test]
    fn scarce_lists_get_plausible_options_without_adding_cards() {
        let words = [Word::new("甘い", "あまい", "Sweet", "Adjective")];
        let active = Target::collect(words.iter());
        let target = &active[0];
        let choices = Pool::new(&active, &FALLBACK).choices(target, "Sweet");
        assert_eq!(choices.len(), 4);
        assert!(choices.iter().skip(1).all(|c| {
            FALLBACK
                .iter()
                .any(|t| t.word.meanings[0] == *c && t.word.kind == "Adjective")
        }));
        let words = [Word::new("食べる", "たべる", "To eat", "Verb")];
        let active = Target::collect(words.iter());
        let t = active.iter().find(|t| t.skill == Skill::Reading).unwrap();
        let choices = Pool::new(&active, &FALLBACK).choices(t, &t.answer());
        assert_eq!(choices.len(), 4);
        assert!(choices.iter().all(|c| c.ends_with("べる")));
    }

    #[test]
    fn sound_and_visual_neighbours_rank_higher() {
        assert!(sound_score("きょう", "きょうと") > sound_score("きょう", "あめ"));
        assert!(
            visual_score(kanji('晴').unwrap(), kanji('時').unwrap())
                > visual_score(kanji('晴').unwrap(), kanji('川').unwrap())
        );
    }
}
