//! One schedule per skill and dictionary identity, independent of list membership.
use chrono::{DateTime, Days, Local, NaiveDate};
use fsrs::{FSRS, MemoryState};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

#[derive(
    Clone, Copy, Debug, Default, Eq, PartialEq, Ord, PartialOrd, Hash, Serialize, Deserialize,
)]
pub enum Skill {
    #[default]
    Meaning,
    Reading,
    Listening,
    KanjiMeaning,
    KanjiReading,
    Recognition,
    Handwriting,
    Comprehension,
    Context,
    SentenceListening,
    Dictation,
    Reconstruction,
    ContextReading,
}

impl Skill {
    pub const BASIC: [Self; 7] = [
        Self::Meaning,
        Self::Reading,
        Self::Listening,
        Self::KanjiMeaning,
        Self::KanjiReading,
        Self::Recognition,
        Self::Handwriting,
    ];
    pub const SENTENCES: [Self; 6] = [
        Self::Comprehension,
        Self::Context,
        Self::SentenceListening,
        Self::Dictation,
        Self::Reconstruction,
        Self::ContextReading,
    ];

    pub fn is_sentence(self) -> bool {
        Self::SENTENCES.contains(&self)
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Meaning => "Word meanings",
            Self::Reading => "Word readings",
            Self::Listening => "Listening",
            Self::KanjiMeaning => "Kanji meanings",
            Self::KanjiReading => "Kanji readings",
            Self::Recognition => "Kanji recognition",
            Self::Handwriting => "Handwriting",
            Self::Comprehension => "Comprehension",
            Self::Context => "Missing word",
            Self::SentenceListening => "Sentence listening",
            Self::Dictation => "Dictation",
            Self::Reconstruction => "Reconstruction",
            Self::ContextReading => "Reading in context",
        }
    }

    pub fn is_kanji(self) -> bool {
        matches!(
            self,
            Self::KanjiMeaning | Self::KanjiReading | Self::Recognition | Self::Handwriting
        )
    }
}

#[derive(Default, Serialize, Deserialize)]
pub struct Learning {
    // In-memory change counter for views that summarize review schedules.
    #[serde(skip)]
    pub(crate) revision: u64,
    pub cards: BTreeMap<Skill, BTreeMap<String, Card>>,
    pub history: BTreeMap<NaiveDate, Counts>,
}

#[derive(Clone, Default, Serialize, Deserialize)]
pub struct Counts {
    pub answered: u64,
    pub correct: u64,
}

#[derive(Clone, Serialize, Deserialize)]
pub struct Card {
    stability: f32,
    stability_fast: f32,
    difficulty: f32,
    last: i64,
    pub due: NaiveDate,
    pub retry_at: Option<i64>,
    pub counts: Counts,
    streak: u32,
}

impl Card {
    pub fn recent(&self, now: DateTime<Local>) -> bool {
        now.timestamp().saturating_sub(self.last) < 14 * 86400
    }

    pub fn ready(&self, now: DateTime<Local>) -> bool {
        self.retry_at
            .map_or_else(|| self.due <= now.date_naive(), |t| t <= now.timestamp())
    }

    pub fn weak(&self) -> bool {
        self.streak < 2 && self.counts.correct < self.counts.answered
    }

    pub fn mastered(&self) -> bool {
        self.streak >= 2 && self.stability >= 21.
    }
}

impl Learning {
    pub fn get(&self, skill: Skill, id: &str) -> Option<&Card> {
        self.cards.get(&skill)?.get(id)
    }

    /// Multiple choice and sentence exercises supply Again or Good. Use real
    /// elapsed time for FSRS, even for early practice and same-day retries.
    pub fn answer(
        &mut self,
        skill: Skill,
        id: &str,
        correct: bool,
        now: DateTime<Local>,
    ) -> Result<String, fsrs::FSRSError> {
        let (card, feedback) = Self::schedule(self.get(skill, id), correct, now)?;
        self.revision += 1;
        let day = self.history.entry(now.date_naive()).or_default();
        day.answered += 1;
        day.correct += u64::from(correct);
        self.cards
            .entry(skill)
            .or_default()
            .insert(id.to_owned(), card);
        Ok(feedback)
    }

    fn schedule(
        old: Option<&Card>,
        correct: bool,
        now: DateTime<Local>,
    ) -> Result<(Card, String), fsrs::FSRSError> {
        let memory = old.map(|c| MemoryState {
            stability: c.stability,
            stability_fast: c.stability_fast,
            difficulty: c.difficulty,
        });
        let elapsed = old.map_or(0., |c| {
            now.timestamp().saturating_sub(c.last).max(0) as f32 / 86400.
        });
        let states = FSRS::default().next_states_with_elapsed_days(memory, 0.9, elapsed)?;
        let next = if correct { states.good } else { states.again };
        let days = next.interval.round().clamp(1., 36500.) as u64;
        let retry = (!correct).then(|| now + chrono::Duration::minutes(10));
        let due = retry.map_or_else(|| now.date_naive() + Days::new(days), |t| t.date_naive());
        let card = Card {
            stability: next.memory.stability,
            stability_fast: next.memory.stability_fast,
            difficulty: next.memory.difficulty,
            last: now.timestamp(),
            due,
            retry_at: retry.map(|t| t.timestamp()),
            counts: Counts {
                answered: old.map_or(0, |c| c.counts.answered) + 1,
                correct: old.map_or(0, |c| c.counts.correct) + u64::from(correct),
            },
            streak: if correct {
                old.map_or(1, |c| c.streak.saturating_add(1))
            } else {
                0
            },
        };
        Ok((
            card,
            if !correct {
                "in 10 minutes".into()
            } else if days == 1 {
                "tomorrow".into()
            } else {
                format!("in {days} days")
            },
        ))
    }
}

/// Only the current automatic miss is reversible. Recompute from its original
/// state and timestamp, including when the user accepts it after midnight.
pub struct Correction {
    before: Option<Card>,
    at: DateTime<Local>,
}

impl Correction {
    pub fn new(previous: Option<&Card>, at: DateTime<Local>) -> Self {
        Self {
            before: previous.cloned(),
            at,
        }
    }

    pub fn accept(
        self,
        learning: &mut Learning,
        skill: Skill,
        id: &str,
    ) -> Result<String, fsrs::FSRSError> {
        let (card, feedback) = Learning::schedule(self.before.as_ref(), true, self.at)?;
        learning.revision += 1;
        learning
            .cards
            .entry(skill)
            .or_default()
            .insert(id.to_owned(), card);
        learning
            .history
            .entry(self.at.date_naive())
            .or_default()
            .correct += 1;
        Ok(feedback)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::{Duration, TimeZone};

    #[test]
    fn schedule_round_trip_midnight_and_relearning() {
        let now = Local.with_ymd_and_hms(2026, 1, 10, 23, 55, 0).unwrap();
        let mut learning = Learning::default();
        learning.answer(Skill::Meaning, "a", false, now).unwrap();
        let c = learning.get(Skill::Meaning, "a").unwrap();
        assert!(c.weak());
        assert!(!c.ready(now + Duration::minutes(9)));
        assert!(c.ready(now + Duration::minutes(10)));
        let mut learning: Learning =
            serde_json::from_slice(&serde_json::to_vec(&learning).unwrap()).unwrap();
        let later = now + Duration::minutes(11);
        learning.answer(Skill::Meaning, "a", true, later).unwrap();
        let c = learning.get(Skill::Meaning, "a").unwrap();
        assert_eq!(c.counts.answered, 2);
        assert!(!c.ready(later));
        assert_eq!(learning.history.len(), 2);
        assert!(learning.get(Skill::Listening, "a").is_none());
        let due = c.due;
        let review = Local
            .from_local_datetime(&due.and_hms_opt(12, 0, 0).unwrap())
            .unwrap();
        assert!(c.ready(review));
        learning.answer(Skill::Meaning, "a", true, review).unwrap();
        let c = learning.get(Skill::Meaning, "a").unwrap();
        assert!(!c.weak());
        assert!(c.due > due);
    }
}
