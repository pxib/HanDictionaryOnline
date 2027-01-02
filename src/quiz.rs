use crate::kanji::{Kanji, kanji};
use crate::{
    data::{Library, Word},
    learning::{Card, Learning, Skill},
};
use rand::seq::{IteratorRandom, SliceRandom};
use std::{
    collections::{HashMap, HashSet},
    sync::LazyLock,
};
use wana_kana::{ConvertJapanese, IsJapaneseChar};

mod distractors;

pub struct Target<'a> {
    pub skill: Skill,
    pub id: String,
    pub word: &'a Word,
    pub example: Option<&'a crate::sentences::Example>,
}

impl<'a> Target<'a> {
    pub fn collect(words: impl Iterator<Item = &'a Word>) -> Vec<Self> {
        let mut targets = vec![];
        let mut seen = HashSet::new();
        let mut characters = HashSet::new();
        for word in words {
            if !seen.insert((&word.term, &word.reading)) {
                continue;
            }
            // Length prefix keeps even manually entered punctuation unambiguous.
            let id = crate::sentences::word_id(word);
            let readable = !word.reading.trim().is_empty();
            let kana = word.term.chars().all(|c| c.is_kana() || c == 'ー');
            for skill in [Skill::Meaning, Skill::Reading, Skill::Listening] {
                if (skill == Skill::Reading && (!readable || kana || word.term == word.reading))
                    || (skill == Skill::Listening && !(readable || kana))
                {
                    continue;
                }
                targets.push(Self {
                    example: None,
                    word,
                    skill,
                    id: id.clone(),
                });
            }
            for ch in word.term.chars() {
                let Some(k) = kanji(ch) else { continue };
                if !characters.insert(ch) {
                    continue;
                }
                for skill in [
                    Skill::KanjiMeaning,
                    Skill::KanjiReading,
                    Skill::Recognition,
                    Skill::Handwriting,
                ] {
                    let available = match skill {
                        Skill::KanjiReading => k.readings().next().is_some(),
                        Skill::Handwriting => {
                            !k.meanings.is_empty() && crate::handwriting::curve_offset(ch).is_some()
                        }
                        _ => !k.meanings.is_empty(),
                    };
                    if available {
                        targets.push(Self {
                            example: None,
                            word,
                            skill,
                            id: ch.to_string(),
                        });
                    }
                }
            }
        }
        targets
    }

    pub fn name(&self) -> &str {
        if let Some(example) = self.example {
            &example.ja
        } else if self.skill.is_kanji() {
            &self.id
        } else {
            &self.word.term
        }
    }

    pub fn progress<'b>(&self, learning: &'b Learning) -> Option<&'b Card> {
        learning.get(self.skill, &self.id)
    }

    fn kanji(&self) -> &'static Kanji {
        kanji(self.id.chars().next().unwrap()).unwrap()
    }

    fn answer(&self) -> String {
        match self.skill {
            Skill::Meaning | Skill::Listening => self.word.meanings[0].clone(),
            Skill::Reading => self.word.reading.clone(),
            Skill::KanjiMeaning => self.kanji().gloss(),
            Skill::KanjiReading => self
                .kanji()
                .readings()
                .choose(&mut rand::rng())
                .unwrap()
                .clone(),
            Skill::Recognition => self.id.clone(),
            _ => unreachable!("only multiple choice questions need distractors"),
        }
    }
}

fn clean_reading(s: &str) -> String {
    let normalized = crate::dictionary::normalize(s).replace(['.', '-', ' ', '・'], "");
    if crate::romaji::is_romaji_query(&normalized)
        && let Some(kana) = crate::romaji::parse_query_primary(&normalized)
    {
        kana
    } else {
        normalized.to_hiragana()
    }
}

pub fn spoken(word: &Word) -> &str {
    if word.reading.trim().is_empty() {
        &word.term
    } else {
        &word.reading
    }
}

#[derive(Clone, Copy, Default, PartialEq)]
pub enum Playback {
    #[default]
    Idle,
    Waiting,
    Heard,
    Failed,
}

pub struct Question {
    pub exercise: Option<Box<crate::sentences::Exercise>>,
    pub word: Word,
    pub skill: Skill,
    pub id: String,
    pub choices: Vec<String>,
    pub answer: usize,
    pub pick: Option<usize>,
    pub playback: Playback,
    pub feedback: String,
}

impl Question {
    pub fn prompt(&self) -> &'static str {
        match self.skill {
            Skill::Meaning => "Choose the English meaning",
            Skill::Reading => "How do you read this word?",
            Skill::Listening => "Listen and choose the English meaning",
            Skill::KanjiMeaning => "What does this kanji mean?",
            Skill::KanjiReading => "Which reading belongs to this kanji?",
            Skill::Recognition => "Which kanji has this meaning?",
            Skill::Handwriting => "Write the kanji",
            Skill::Comprehension => "What does this sentence mean?",
            Skill::Context => "Supply the missing Japanese word.",
            Skill::SentenceListening => "Listen and recall the meaning.",
            Skill::Dictation => "Write what you hear in Japanese.",
            Skill::Reconstruction => "Put the pieces in order.",
            Skill::ContextReading => "How do you read the marked word here?",
        }
    }

    pub fn clue(&self) -> String {
        if matches!(self.skill, Skill::Recognition | Skill::Handwriting) {
            kanji(self.id.chars().next().unwrap()).unwrap().gloss()
        } else {
            self.id.clone()
        }
    }

    pub fn explanation(&self) -> String {
        if let Some(ex) = &self.exercise {
            return format!("{}   ·   {}", ex.example.ja, ex.example.translations[0][0]);
        }
        if self.skill.is_kanji() {
            let k = kanji(self.id.chars().next().unwrap()).unwrap();
            let readings = if self.skill == Skill::KanjiReading {
                self.choices[self.answer].clone()
            } else {
                k.on.iter()
                    .take(2)
                    .chain(k.kun.iter().take(2))
                    .map(String::as_str)
                    .collect::<Vec<_>>()
                    .join("、")
            };
            format!(
                "{}    {}    ·    {}    ·    {}",
                self.id,
                k.gloss(),
                readings,
                self.word.term
            )
        } else {
            format!(
                "{}    {}    ·    {}",
                self.word.term, self.word.reading, self.word.meanings[0]
            )
        }
    }
}

pub struct Quiz {
    pub correction: Option<crate::learning::Correction>,
    pub name: String,
    pub questions: Vec<Question>,
    pub index: usize,
    pub skipped: usize,
}

// Supplement the noun-heavy starter lists without adding to the user's library.
static FALLBACK: LazyLock<Vec<Target<'static>>> = LazyLock::new(|| {
    static WORDS: LazyLock<Vec<Word>> = LazyLock::new(|| {
        Library::default()
            .lists
            .into_iter()
            .flat_map(|l| l.words)
            .chain(crate::data::bundled_words(include_str!(
                "../assets/distractors.tsv"
            )))
            .collect()
    });
    Target::collect(WORDS.iter())
});

impl Quiz {
    pub fn build(name: String, selected: &[&Target<'_>], pool: &[Target<'_>]) -> Self {
        let mut rng = rand::rng();
        let candidates = std::cell::LazyCell::new(|| distractors::Pool::new(pool, &FALLBACK));
        let mut questions = Vec::new();
        for &t in selected {
            if t.example.is_some() || t.skill == Skill::Handwriting {
                questions.push(Question {
                    word: t.word.clone(),
                    skill: t.skill,
                    id: t.id.clone(),
                    exercise: t.example.map(|example| {
                        Box::new(crate::sentences::Exercise::new(example, t.word, t.skill))
                    }),
                    // Manual and automatic ratings both map to Again (0) or Good (1).
                    answer: 1,
                    choices: vec![],
                    pick: None,
                    playback: Playback::Idle,
                    feedback: String::new(),
                });
                continue;
            }
            let correct = t.answer();
            let mut choices = candidates.choices(t, &correct);
            if choices.len() < 2 {
                continue;
            }
            choices.shuffle(&mut rng);
            questions.push(Question {
                exercise: None,
                word: t.word.clone(),
                skill: t.skill,
                id: t.id.clone(),
                answer: choices.iter().position(|m| m == &correct).unwrap(),
                choices,
                pick: None,
                playback: Playback::Idle,
                feedback: String::new(),
            });
        }
        Self {
            name,
            correction: None,
            questions,
            index: 0,
            skipped: 0,
        }
    }

    pub fn retry(&mut self, missed_only: bool) {
        self.correction = None;
        if missed_only {
            self.questions.retain(|q| q.pick != Some(q.answer));
        }
        let mut rng = rand::rng();
        self.questions.shuffle(&mut rng);
        for q in &mut self.questions {
            if let Some(ex) = &mut q.exercise {
                **ex = crate::sentences::Exercise::new(&ex.example, &q.word, q.skill);
            } else if !q.choices.is_empty() {
                let answer = q.choices[q.answer].clone();
                q.choices.shuffle(&mut rng);
                q.answer = q.choices.iter().position(|c| *c == answer).unwrap();
            }
            q.pick = None;
            q.playback = Playback::Idle;
            q.feedback.clear();
        }
        self.index = 0;
        self.skipped = 0;
    }

    pub fn score(&self) -> usize {
        self.questions
            .iter()
            .filter(|q| q.pick == Some(q.answer))
            .count()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn one_word_quiz_and_review() {
        let dog = Word::new("犬", "いぬ", "Dog", "Noun");
        let pool = Target::collect(std::iter::once(&dog));
        let mut quiz = Quiz::build("Test".into(), &pool.iter().collect::<Vec<_>>(), &pool);
        assert_eq!(quiz.questions.len(), 7);
        for q in &mut quiz.questions {
            if q.skill == Skill::Handwriting {
                assert!(q.choices.is_empty());
                assert_eq!(q.id, "犬");
                assert!(q.clue().contains("dog"));
                q.pick = Some(1);
                continue;
            }
            assert_eq!(q.choices.iter().collect::<HashSet<_>>().len(), 4);
            let answer = &q.choices[q.answer];
            match q.skill {
                Skill::Listening | Skill::Meaning => assert_eq!(answer, "Dog"),
                Skill::Reading => assert_eq!(answer, "いぬ"),
                Skill::Recognition => assert_eq!(answer, "犬"),
                Skill::KanjiReading => {
                    assert!(kanji('犬').unwrap().readings().any(|s| s == answer))
                }
                Skill::KanjiMeaning => assert!(answer.contains("dog")),
                _ => unreachable!(),
            }
            q.pick = Some(if q.skill == Skill::Recognition {
                (q.answer + 1) % 4
            } else {
                q.answer
            });
        }
        assert_eq!(quiz.score(), 6);
        quiz.retry(true);
        assert_eq!(quiz.questions.len(), 1);
        let q = &quiz.questions[0];
        assert_eq!(q.skill, Skill::Recognition);
        assert_eq!(q.choices[q.answer], "犬");
        assert!(q.pick.is_none());
    }

    #[test]
    fn exercise_eligibility_and_ambiguity() {
        let words = [
            Word::new("橋", "はし", "Bridge", ""),
            Word::new("箸", "ハシ", "Chopsticks", ""),
            Word::new("天気", "", "Weather", ""),
            Word::new("こんにちは", "", "Hello", ""),
        ];
        let pool = Target::collect(words.iter());
        let listening: Vec<_> = pool
            .iter()
            .filter(|t| t.skill == Skill::Listening)
            .collect();
        assert_eq!(listening.len(), 3);
        assert_eq!(spoken(listening[2].word), "こんにちは");
        assert_eq!(pool.iter().filter(|t| t.skill == Skill::Reading).count(), 2);
        let quiz = Quiz::build("Test".into(), &listening, &pool);
        assert!(
            !quiz.questions[0]
                .choices
                .contains(&"Chopsticks".to_string())
        );
    }

    #[test]
    fn kanji_distractors_exclude_alternate_readings() {
        let library = Library::default();
        let pool = Target::collect(library.lists.iter().flat_map(|l| &l.words));
        let kanji: Vec<_> = pool
            .iter()
            .filter(|t| t.skill == Skill::KanjiReading)
            .collect();
        let quiz = Quiz::build("Kanji".into(), &kanji, &pool);
        assert_eq!(quiz.questions.len(), kanji.len());
        for (q, t) in quiz.questions.iter().zip(kanji) {
            let readings: Vec<_> = t.kanji().readings().map(|s| clean_reading(s)).collect();
            assert_eq!(q.choices.len(), 4);
            for (i, choice) in q.choices.iter().enumerate() {
                assert_eq!(readings.contains(&clean_reading(choice)), i == q.answer);
            }
        }
    }
}
