use crate::data::{Library, Word};
use rand::seq::SliceRandom;

pub struct Question {
    pub word: Word,
    pub choices: Vec<String>,
    pub answer: usize,
    pub pick: Option<usize>,
}
pub struct Quiz {
    pub name: String,
    pub questions: Vec<Question>,
    pub index: usize,
}

impl Quiz {
    pub fn new(name: String, mut words: Vec<Word>) -> Self {
        let mut rng = rand::rng();
        words.shuffle(&mut rng);
        let fallback = Library::default();
        let mut questions = Vec::new();
        for word in &words {
            let mut choices = vec![word.meanings[0].clone()];
            for pool in std::iter::once(words.as_slice())
                .chain(fallback.lists.iter().map(|l| l.words.as_slice()))
            {
                let mut others: Vec<_> = pool.iter().filter(|w| w.term != word.term).collect();
                others.shuffle(&mut rng);
                for other in others {
                    let candidate = &other.meanings[0];
                    if !choices.contains(candidate) && !word.meanings.contains(candidate) {
                        choices.push(candidate.clone());
                    }
                    if choices.len() == 4 {
                        break;
                    }
                }
                if choices.len() == 4 {
                    break;
                }
            }
            choices.shuffle(&mut rng);
            let answer = choices.iter().position(|m| *m == word.meanings[0]).unwrap();
            questions.push(Question {
                word: word.clone(),
                choices,
                answer,
                pick: None,
            });
        }
        Self {
            name,
            questions,
            index: 0,
        }
    }
    pub fn score(&self) -> usize {
        self.questions
            .iter()
            .filter(|q| q.pick == Some(q.answer))
            .count()
    }
    pub fn missed(&self) -> Vec<Word> {
        self.questions
            .iter()
            .filter(|q| q.pick != Some(q.answer))
            .map(|q| q.word.clone())
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn one_word_quiz_and_review() {
        let mut quiz = Quiz::new("Test".into(), vec![Word::new("犬", "いぬ", "Dog", "Noun")]);
        let q = &mut quiz.questions[0];
        assert_eq!(q.choices.len(), 4);
        assert_eq!(q.choices[q.answer], "Dog");
        q.pick = Some((q.answer + 1) % 4);
        assert_eq!(quiz.missed()[0].term, "犬");
        quiz.questions[0].pick = Some(quiz.questions[0].answer);
        assert_eq!(quiz.score(), 1);
        assert!(quiz.missed().is_empty());
    }
}
