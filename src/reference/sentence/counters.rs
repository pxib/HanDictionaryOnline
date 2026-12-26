//! Productive Japanese counters. A compound may be absent even when its
//! counter is in JMdict. Keep the headword and the spoken form separate.
use super::{Word, context, find};

struct Count {
    tens: usize,
    ones: usize,
    unit: char,
}

impl Count {
    // Accept 1–99 in ordinary decimal or kanji notation. Don't guess at
    // padded identifiers, mixed scripts or partial runs of digits.
    fn parse(text: &str) -> Option<Self> {
        if !text.starts_with(context::numeral) {
            return None;
        }
        let unit = text.chars().next_back()?;
        if !matches!(unit, '本' | '匹' | '杯' | '分') {
            return None;
        }
        let number = text.strip_suffix(unit)?;
        let kanji = |s: &str| {
            ["一", "二", "三", "四", "五", "六", "七", "八", "九"]
                .iter()
                .position(|&k| k == s)
                .map(|i| i + 1)
        };
        let (tens, ones) = if let Some((left, right)) = number.split_once('十') {
            let tens = if left.is_empty() { 1 } else { kanji(left)? };
            let ones = if right.is_empty() { 0 } else { kanji(right)? };
            (tens, ones)
        } else if let Some(n) = kanji(number) {
            (0, n)
        } else {
            let digits = crate::dictionary::normalize(number);
            if digits.len() > 2
                || digits.starts_with('0')
                || !digits.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let n = digits.parse::<usize>().ok()?;
            (n / 10, n % 10)
        };
        Some(Self { tens, ones, unit })
    }

    fn headword(&self) -> (&'static str, &'static str) {
        match self.unit {
            '本' => ("本", "ほん"),
            '匹' => ("匹", "ひき"),
            '杯' => ("杯", "はい"),
            '分' => ("分", "ふん"),
            _ => unreachable!(),
        }
    }

    fn kana(&self) -> String {
        const DIGITS: [&str; 10] = [
            "",
            "いち",
            "に",
            "さん",
            "よん",
            "ご",
            "ろく",
            "なな",
            "はち",
            "きゅう",
        ];
        let mut reading = String::new();
        if self.tens > 1 {
            reading.push_str(DIGITS[self.tens]);
        }
        if self.tens > 0 && self.ones != 0 {
            reading.push_str("じゅう");
        }
        // 1, 6, 8 and multiples of 10 contract before these counters.
        reading.push_str(match self.ones {
            0 => "じゅっ",
            1 => "いっ",
            6 => "ろっ",
            8 => "はっ",
            n => DIGITS[n],
        });
        let suffix = match self.unit {
            '本' => ["ほん", "ぼん", "ぽん"],
            '匹' => ["ひき", "びき", "ぴき"],
            '杯' => ["はい", "ばい", "ぱい"],
            '分' => ["ふん", "ぷん", "ぷん"],
            _ => unreachable!(),
        };
        reading.push_str(match self.ones {
            0 | 1 | 6 | 8 => suffix[2],
            3 => suffix[1],
            4 if self.unit == '分' => "ぷん",
            _ => suffix[0],
        });
        reading
    }
}

pub(super) fn preferred(text: &str, before: &str, after: &str) -> Option<String> {
    let count = Count::parse(text)?;
    if count.unit == '分'
        && !context::minutes(before, after)
        && !text.starts_with(|c: char| c.is_numeric())
    {
        return None;
    }
    Some(count.kana())
}

pub(super) fn fallback(text: &str) -> Option<Word> {
    let (term, reading) = Count::parse(text)?.headword();
    let mut entry = find(term, reading, "")?;
    if term != "分" {
        entry.senses.retain(|s| s.pos.iter().any(|p| p == "ctr"));
    }
    entry.as_word(term, reading)
}

pub(crate) fn counter_reading(surface: &str, word: &Word) -> Option<String> {
    let count = Count::parse(surface)?;
    (count.headword() == (word.term.as_str(), word.reading.as_str())).then(|| count.kana())
}
