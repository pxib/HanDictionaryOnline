//! Productive Japanese counters. A compound may be absent even when its
//! counter is in JMdict. Keep the headword and the spoken form separate.
use super::{Word, context, find};

#[derive(Clone, Copy)]
enum Amount {
    Interrogative,
    Number {
        hundreds: usize,
        tens: usize,
        ones: usize,
    },
}

struct Count {
    amount: Amount,
    unit: &'static str,
}

const UNITS: &[&str] = &[
    "時間", "か月", "ヶ月", "ヵ月", "カ月", "本", "匹", "杯", "分", "羽", "枚", "個", "回", "冊",
    "台", "階", "歳", "才", "頭", "着", "件", "軒", "足", "泊", "人", "秒", "年", "円", "番", "度",
];

fn is_month_counter(unit: &str) -> bool {
    matches!(unit, "か月" | "ヶ月" | "ヵ月" | "カ月")
}

impl Count {
    // Accept 1–999 in ordinary decimal or kanji notation, plus 何+counter for
    // unambiguous units. Don't guess at padded identifiers or partial runs.
    fn parse(text: &str) -> Option<Self> {
        let (&unit, number) = UNITS
            .iter()
            .find_map(|u| text.strip_suffix(u).map(|num| (u, num)))?;
        if number == "何" {
            if unit == "分" {
                return None;
            }
            return Some(Self {
                amount: Amount::Interrogative,
                unit,
            });
        }
        if number.is_empty() || !number.starts_with(context::numeral) {
            return None;
        }
        let kanji = |s: &str| {
            ["一", "二", "三", "四", "五", "六", "七", "八", "九"]
                .iter()
                .position(|&k| k == s)
                .map(|i| i + 1)
        };
        let (hundreds, tens, ones) = if number.contains(['百', '十']) {
            let (hundreds, rest) = if let Some((left, right)) = number.split_once('百') {
                let h = if left.is_empty() { 1 } else { kanji(left)? };
                (h, right)
            } else {
                (0, number)
            };
            let (tens, ones) = if let Some((left, right)) = rest.split_once('十') {
                let t = if left.is_empty() { 1 } else { kanji(left)? };
                let o = if right.is_empty() { 0 } else { kanji(right)? };
                (t, o)
            } else if rest.is_empty() {
                (0, 0)
            } else {
                (0, kanji(rest)?)
            };
            (hundreds, tens, ones)
        } else if let Some(n) = kanji(number) {
            (0, 0, n)
        } else {
            let digits = crate::dictionary::normalize(number);
            if digits.is_empty()
                || digits.len() > 3
                || digits.starts_with('0')
                || !digits.bytes().all(|b| b.is_ascii_digit())
            {
                return None;
            }
            let n = digits.parse::<usize>().ok()?;
            (n / 100, (n / 10) % 10, n % 10)
        };
        if hundreds == 0 && tens == 0 && ones == 0 {
            return None;
        }
        Some(Self {
            amount: Amount::Number {
                hundreds,
                tens,
                ones,
            },
            unit,
        })
    }

    fn headword(&self) -> (&'static str, &'static str) {
        match self.unit {
            "本" => ("本", "ほん"),
            "匹" => ("匹", "ひき"),
            "杯" => ("杯", "はい"),
            "分" => ("分", "ふん"),
            "羽" => ("羽", "わ"),
            "枚" => ("枚", "まい"),
            "個" => ("個", "こ"),
            "回" => ("回", "かい"),
            "冊" => ("冊", "さつ"),
            "台" => ("台", "だい"),
            "階" => ("階", "かい"),
            "歳" | "才" => ("歳", "さい"),
            "頭" => ("頭", "とう"),
            "着" => ("着", "ちゃく"),
            "件" => ("件", "けん"),
            "軒" => ("軒", "けん"),
            "足" => ("足", "そく"),
            "泊" => ("泊", "はく"),
            "人" => ("人", "にん"),
            "秒" => ("秒", "びょう"),
            "年" => ("年", "ねん"),
            "円" => ("円", "えん"),
            "番" => ("番", "ばん"),
            "度" => ("度", "ど"),
            "時間" => ("時間", "じかん"),
            u if is_month_counter(u) => ("ヶ月", "かげつ"),
            _ => unreachable!(),
        }
    }

    fn interrogative_kana(&self) -> String {
        let suffix = match self.unit {
            "本" => "ぼん",
            "匹" => "びき",
            "杯" => "ばい",
            "階" => "がい",
            "軒" => "げん",
            "足" => "ぞく",
            "泊" => "ぱく",
            _ => self.headword().1,
        };
        format!("なん{suffix}")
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
        const HUNDREDS: [&str; 10] = [
            "",
            "ひゃく",
            "にひゃく",
            "さんびゃく",
            "よんひゃく",
            "ごひゃく",
            "ろっぴゃく",
            "ななひゃく",
            "はっぴゃく",
            "きゅうひゃく",
        ];
        const HUNDREDS_GEMINATE: [&str; 10] = [
            "",
            "ひゃっ",
            "にひゃっ",
            "さんびゃっ",
            "よんひゃっ",
            "ごひゃっ",
            "ろっぴゃっ",
            "ななひゃっ",
            "はっぴゃっ",
            "きゅうひゃっ",
        ];

        let Amount::Number {
            hundreds,
            tens,
            ones,
        } = self.amount
        else {
            return self.interrogative_kana();
        };

        let mut reading = String::new();
        let exact_hundred = hundreds > 0 && tens == 0 && ones == 0;
        let geminates_hundred = matches!(
            self.unit,
            "本" | "匹" | "杯" | "分" | "個" | "回" | "階" | "件" | "軒" | "泊"
        ) || is_month_counter(self.unit);

        if exact_hundred {
            reading.push_str(if geminates_hundred {
                HUNDREDS_GEMINATE[hundreds]
            } else {
                HUNDREDS[hundreds]
            });
            reading.push_str(match self.unit {
                "本" => "ぽん",
                "匹" => "ぴき",
                "杯" => "ぱい",
                "分" => "ぷん",
                "泊" => "ぱく",
                _ => self.headword().1,
            });
            return reading;
        }

        if hundreds > 0 {
            reading.push_str(HUNDREDS[hundreds]);
        }
        if tens > 1 {
            reading.push_str(DIGITS[tens]);
        }
        if tens > 0 && ones != 0 {
            reading.push_str("じゅう");
        }
        match self.unit {
            "羽" | "枚" | "台" | "秒" | "番" | "度" => {
                reading.push_str(if ones == 0 { "じゅう" } else { DIGITS[ones] });
                reading.push_str(self.headword().1);
            }
            "人" => {
                if hundreds == 0 && tens == 0 && ones == 1 {
                    return "ひとり".to_owned();
                }
                if hundreds == 0 && tens == 0 && ones == 2 {
                    return "ふたり".to_owned();
                }
                reading.push_str(match ones {
                    0 => "じゅう",
                    4 => "よ",
                    _ => DIGITS[ones],
                });
                reading.push_str("にん");
            }
            "年" | "円" => {
                reading.push_str(match ones {
                    0 => "じゅう",
                    4 => "よ",
                    _ => DIGITS[ones],
                });
                reading.push_str(self.headword().1);
            }
            "時間" => {
                reading.push_str(match ones {
                    0 => "じゅう",
                    4 => "よ",
                    9 => "く",
                    _ => DIGITS[ones],
                });
                reading.push_str("じかん");
            }
            "個" | "回" | "階" | "件" | "軒" => {
                reading.push_str(match ones {
                    0 => "じゅっ",
                    1 => "いっ",
                    6 => "ろっ",
                    8 => "はっ",
                    n => DIGITS[n],
                });
                reading.push_str(match (self.unit, ones) {
                    ("階", 3) => "がい",
                    ("軒", 3) => "げん",
                    _ => self.headword().1,
                });
            }
            u if is_month_counter(u) => {
                reading.push_str(match ones {
                    0 => "じゅっ",
                    1 => "いっ",
                    6 => "ろっ",
                    8 => "はっ",
                    n => DIGITS[n],
                });
                reading.push_str("かげつ");
            }
            "冊" | "歳" | "才" | "頭" | "着" | "足" => {
                reading.push_str(match ones {
                    0 => "じゅっ",
                    1 => "いっ",
                    8 => "はっ",
                    n => DIGITS[n],
                });
                reading.push_str(match (self.unit, ones) {
                    ("足", 3) => "ぞく",
                    _ => self.headword().1,
                });
            }
            "泊" => {
                reading.push_str(match ones {
                    0 => "じゅっ",
                    1 => "いっ",
                    6 => "ろっ",
                    8 => "はっ",
                    n => DIGITS[n],
                });
                reading.push_str(match ones {
                    0 | 1 | 3 | 6 | 8 => "ぱく",
                    _ => "はく",
                });
            }
            "本" | "匹" | "杯" | "分" => {
                // 1, 6, 8 and multiples of 10 contract before these counters.
                reading.push_str(match ones {
                    0 => "じゅっ",
                    1 => "いっ",
                    6 => "ろっ",
                    8 => "はっ",
                    n => DIGITS[n],
                });
                let suffix = match self.unit {
                    "本" => ["ほん", "ぼん", "ぽん"],
                    "匹" => ["ひき", "びき", "ぴき"],
                    "杯" => ["はい", "ばい", "ぱい"],
                    "分" => ["ふん", "ぷん", "ぷん"],
                    _ => unreachable!(),
                };
                reading.push_str(match ones {
                    0 | 1 | 6 | 8 => suffix[2],
                    3 => suffix[1],
                    4 if self.unit == "分" => "ぷん",
                    _ => suffix[0],
                });
            }
            _ => unreachable!(),
        }
        reading
    }
}

pub(super) fn preferred(text: &str, before: &str, after: &str) -> Option<String> {
    let count = Count::parse(text)?;
    if count.unit == "人" && after.starts_with('前') {
        return None;
    }
    if count.unit == "分"
        && !context::minutes(before, after)
        && !text.starts_with(|c: char| c.is_numeric())
    {
        return None;
    }
    if matches!(
        count.amount,
        Amount::Number {
            hundreds: 0,
            tens: 2,
            ones: 0
        }
    ) && matches!(count.unit, "歳" | "才")
    {
        return None;
    }
    Some(count.kana())
}

pub(super) fn fallback(text: &str) -> Option<Word> {
    let count = Count::parse(text)?;
    let (term, reading) = count.headword();
    let mut entry = if is_month_counter(count.unit) {
        find("か月", "かげつ", "").or_else(|| find("ヶ月", "かげつ", ""))?
    } else {
        find(term, reading, "")?
    };
    if term != "分"
        && entry
            .senses
            .iter()
            .any(|s| s.pos.iter().any(|p| p == "ctr"))
    {
        entry.senses.retain(|s| s.pos.iter().any(|p| p == "ctr"));
    }
    entry.as_word(term, reading)
}

pub(crate) fn counter_reading(surface: &str, word: &Word) -> Option<String> {
    let count = Count::parse(surface)?;
    (count.headword() == (word.term.as_str(), word.reading.as_str())).then(|| count.kana())
}
