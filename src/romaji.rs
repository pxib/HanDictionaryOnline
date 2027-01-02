//! Shared romaji conversion, spacing, number reading, and query parsing.
use wana_kana::ConvertJapanese;

pub(crate) fn particle_romaji(particle: char) -> Option<&'static str> {
    match particle {
        'は' => Some("wa"),
        'へ' => Some("e"),
        'を' => Some("o"),
        _ => None,
    }
}

pub(crate) fn is_common_particle(s: &str) -> bool {
    matches!(
        s,
        "は" | "が" | "を" | "に" | "へ" | "で" | "と" | "の" | "も" | "か" | "ね" | "よ"
    )
}

/// Convert kana to romaji consistently, pronouncing `を` as `o` and keeping
/// katakana intact so `ー` lengthens the preceding vowel.
pub(crate) fn kana_to_romaji(text: &str) -> String {
    if text.contains('を') {
        text.replace('を', "お").to_romaji()
    } else {
        text.to_romaji()
    }
}

/// Convert a standalone conjugated kana form to romaji, separating `ませんでした`.
pub(crate) fn kana_form_romaji(text: &str) -> String {
    if let Some(stem) = text.strip_suffix("でした")
        && stem.ends_with("ません")
        && stem.len() > "ません".len()
    {
        return format!("{} deshita", kana_to_romaji(stem));
    }
    kana_to_romaji(text)
}

pub(crate) fn integer_romaji(digits: &str) -> String {
    if digits.is_empty() || digits.len() > 16 || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return digits.to_owned();
    }
    let mut parts = Vec::new();
    for (group, chunk) in digits.as_bytes().rchunks(4).enumerate() {
        let mut value = String::new();
        for (place, &digit) in chunk.iter().rev().enumerate().rev() {
            let number = [
                "", "ichi", "ni", "san", "yon", "go", "roku", "nana", "hachi", "kyuu",
            ][(digit - b'0') as usize];
            if digit != b'0' && !value.is_empty() {
                value.push(' ');
            }
            match (place, digit) {
                (_, b'0') => continue,
                (2, b'3') => value.push_str("sanbyaku"),
                (2, b'6') => value.push_str("roppyaku"),
                (2, b'8') => value.push_str("happyaku"),
                (3, b'1') if group > 0 => value.push_str("issen"),
                (3, b'3') => value.push_str("sanzen"),
                (3, b'8') => value.push_str("hassen"),
                _ => {
                    if place == 0 || digit != b'1' {
                        value.push_str(number);
                    }
                    value.push_str(["", "juu", "hyaku", "sen"][place]);
                }
            }
        }
        if !value.is_empty() {
            let unit = ["", "man", "oku", "chou"][group];
            if group == 0 {
                parts.push(value);
            } else if value.contains(' ') {
                parts.push(format!("{value} {unit}"));
            } else if group == 3 {
                let combined = if value == "ichi" {
                    "itchou".to_owned()
                } else if value == "hachi" {
                    "hatchou".to_owned()
                } else if let Some(prefix) = value.strip_suffix("juu") {
                    format!("{prefix}jutchou")
                } else {
                    format!("{value}chou")
                };
                parts.push(combined);
            } else {
                parts.push(format!("{value}{unit}"));
            }
        }
    }
    if parts.is_empty() {
        return "zero".into();
    }
    parts.reverse();
    parts.join(" ")
}

fn is_opening_delimiter(ch: char) -> bool {
    matches!(
        ch,
        '(' | '[' | '{' | '「' | '『' | '（' | '【' | '［' | '〈' | '《' | '‘' | '“'
    )
}

pub(crate) fn needs_space(previous: &str, value: &str) -> bool {
    previous.ends_with(|c: char| !c.is_whitespace() && !is_opening_delimiter(c))
        && value.starts_with(|c: char| c.is_alphanumeric() || is_opening_delimiter(c))
}

pub(crate) fn gap_romaji(gap: &str) -> String {
    let mut result = String::new();
    let mut rest = gap;
    let digit = crate::reference::is_decimal_digit;
    let append = |out: &mut String, piece: &str| {
        if piece.is_empty() {
            return;
        }
        if needs_space(out, piece) {
            out.push(' ');
        }
        out.push_str(piece);
    };
    let attached_left = |first: Option<char>, second: Option<char>| match first {
        Some('-' | '+' | '－' | '$' | '¥' | '￥' | '_') => true,
        Some('.') => second.is_some_and(|c| digit(c) || c.is_ascii_alphabetic()),
        Some(',' | '．' | '，' | ':' | '：' | '/' | '／' | '〜' | '～') => {
            second.is_some_and(digit)
        }
        Some(c) => c.is_ascii_alphabetic(),
        None => false,
    };
    let attached_right = |first: Option<char>, second: Option<char>| match first {
        Some('%' | '％' | '°' | '℃' | '_') => true,
        Some('.' | ',' | '．' | '，' | '-' | '－' | ':' | '：' | '/' | '／' | '〜' | '～') => {
            second.is_some_and(digit)
        }
        Some(c) => c.is_ascii_alphabetic(),
        None => false,
    };
    while let Some(index) = rest.find(digit) {
        let (before, tail) = rest.split_at(index);
        append(&mut result, &kana_to_romaji(before));
        let end = tail.find(|c: char| !digit(c)).unwrap_or(tail.len());
        let (raw, after) = tail.split_at(end);
        let digits = crate::dictionary::normalize(raw);
        let mut left = gap[..gap.len() - tail.len()].chars().rev();
        let mut right = after.chars();
        if digits.len() <= 16
            && (digits.len() == 1 || !digits.starts_with('0'))
            && !attached_left(left.next(), left.next())
            && !attached_right(right.next(), right.next())
        {
            append(&mut result, &integer_romaji(&digits));
        } else {
            result.push_str(raw);
        }
        rest = after;
    }
    append(&mut result, &kana_to_romaji(rest));
    result
}

fn is_romaji_char(ch: char) -> bool {
    ch.is_ascii()
        || matches!(
            ch,
            'ā' | 'ī'
                | 'ū'
                | 'ē'
                | 'ō'
                | 'â'
                | 'î'
                | 'û'
                | 'ê'
                | 'ô'
                | 'Ā'
                | 'Ī'
                | 'Ū'
                | 'Ē'
                | 'Ō'
                | 'Â'
                | 'Î'
                | 'Û'
                | 'Ê'
                | 'Ô'
                | '’'
        )
}

pub(crate) fn is_romaji_query(query: &str) -> bool {
    !query.is_empty()
        && query.chars().any(char::is_alphabetic)
        && query.chars().all(is_romaji_char)
}

fn is_vowel_or_macron(ch: char) -> bool {
    matches!(
        ch,
        'a' | 'i'
            | 'u'
            | 'e'
            | 'o'
            | 'ā'
            | 'ī'
            | 'ū'
            | 'ē'
            | 'ō'
            | 'â'
            | 'î'
            | 'û'
            | 'ê'
            | 'ô'
    )
}

fn normalize_hepburn_m(s: &str) -> String {
    let chars: Vec<char> = s
        .chars()
        .flat_map(char::to_lowercase)
        .map(|ch| if ch == '’' { '\'' } else { ch })
        .collect();
    let mut out = String::with_capacity(s.len());
    for i in 0..chars.len() {
        let ch = chars[i];
        if ch == 'm'
            && i > 0
            && is_vowel_or_macron(chars[i - 1])
            && chars
                .get(i + 1)
                .is_some_and(|next| matches!(next, 'b' | 'p' | 'm'))
        {
            out.push('n');
        } else {
            out.push(ch);
        }
    }
    out
}

fn expand_macrons(s: &str) -> Vec<String> {
    let ambiguous = s
        .chars()
        .filter(|ch| matches!(ch, 'ō' | 'ô' | 'ē' | 'ê'))
        .count();
    let mut out = vec![String::with_capacity(s.len())];
    for ch in s.chars() {
        match ch {
            'ā' | 'â' => {
                for item in &mut out {
                    item.push_str("aa");
                }
            }
            'ī' | 'î' => {
                for item in &mut out {
                    item.push_str("ii");
                }
            }
            'ū' | 'û' => {
                for item in &mut out {
                    item.push_str("uu");
                }
            }
            'ō' | 'ô' | 'ē' | 'ê' => {
                let (primary, alt) = if matches!(ch, 'ō' | 'ô') {
                    ("ou", "oo")
                } else {
                    ("ei", "ee")
                };
                if ambiguous <= 3 {
                    let existing = out.len();
                    for i in 0..existing {
                        let mut copy = out[i].clone();
                        out[i].push_str(primary);
                        copy.push_str(alt);
                        out.push(copy);
                    }
                } else {
                    if out.len() == 1 {
                        let copy = out[0].clone();
                        out.push(copy);
                    }
                    out[0].push_str(primary);
                    out[1].push_str(alt);
                }
            }
            _ => {
                for item in &mut out {
                    item.push(ch);
                }
            }
        }
    }
    out
}

fn collapse_romaji_token(s: &str) -> String {
    s.chars()
        .filter(|ch| !ch.is_whitespace() && *ch != '-')
        .collect()
}

pub(crate) fn parse_query_variants(query: &str) -> Vec<String> {
    let trimmed = query.trim();
    if !is_romaji_query(trimmed) {
        return Vec::new();
    }
    let normalized = normalize_hepburn_m(trimmed);
    let expanded = expand_macrons(&normalized);
    let mut variants = Vec::new();
    let mut push_unique = |candidate: String| {
        if !candidate.is_empty()
            && !candidate.chars().any(|c| c.is_ascii_alphabetic())
            && !variants.contains(&candidate)
        {
            variants.push(candidate);
        }
    };
    for item in expanded {
        let collapsed = collapse_romaji_token(&item);
        if collapsed == "konnichiwa" {
            push_unique("こんにちは".to_owned());
        } else if collapsed == "konbanwa" {
            push_unique("こんばんは".to_owned());
        }
        push_unique(collapsed.to_hiragana());

        let words: Vec<&str> = item.split_whitespace().collect();
        if words.len() > 1 {
            let mut changed = false;
            let mapped: Vec<&str> = words
                .iter()
                .enumerate()
                .map(|(i, &w)| match w {
                    "wa" if i > 0 => {
                        changed = true;
                        "ha"
                    }
                    "o" => {
                        changed = true;
                        "wo"
                    }
                    "e" => {
                        changed = true;
                        "he"
                    }
                    other => other,
                })
                .collect();
            if changed {
                let joined = mapped.concat().replace('-', "");
                push_unique(joined.to_hiragana());
            }
        }
    }
    variants
}

pub(crate) fn parse_query_primary(query: &str) -> Option<String> {
    parse_query_variants(query).into_iter().next()
}

pub(crate) fn matches_reading(reading: &str, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return false;
    }
    let roman = kana_to_romaji(reading).to_lowercase();
    if roman.contains(&q) || roman.replace('\'', "").contains(&q) {
        return true;
    }
    if is_romaji_query(&q) {
        let hira = reading.to_hiragana();
        return parse_query_variants(&q).iter().any(|v| hira.contains(v));
    }
    false
}

pub(crate) fn matches_reading_exact(reading: &str, query: &str) -> bool {
    let q = query.trim().to_lowercase();
    if q.is_empty() {
        return false;
    }
    let roman = kana_to_romaji(reading).to_lowercase();
    if roman == q || roman.replace('\'', "") == q {
        return true;
    }
    if is_romaji_query(&q) {
        let hira = reading.to_hiragana();
        return parse_query_variants(&q).iter().any(|v| hira == *v);
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kana_conversion_rules() {
        assert_eq!(kana_to_romaji("を"), "o");
        assert_eq!(kana_to_romaji("きをつける"), "kiotsukeru");
        assert_eq!(kana_to_romaji("コーヒー"), "koohii");
        assert_eq!(kana_form_romaji("たべませんでした"), "tabemasen deshita");
        assert_eq!(kana_form_romaji("たべました"), "tabemashita");
    }

    #[test]
    fn integer_readings() {
        for (input, expected) in [
            ("0", "zero"),
            ("42", "yonjuu ni"),
            ("3680", "sanzen roppyaku hachijuu"),
            ("8300", "hassen sanbyaku"),
            ("10001", "ichiman ichi"),
            ("120000", "juu ni man"),
            ("420000", "yonjuu ni man"),
            ("10000000", "issenman"),
            ("100000000000", "issenoku"),
            ("1000000000000", "itchou"),
            ("8000000000000", "hatchou"),
            ("10000000000000", "jutchou"),
        ] {
            assert_eq!(integer_romaji(input), expected, "{input}");
        }
    }

    #[test]
    fn gap_and_delimiter_spacing() {
        assert_eq!(gap_romaji("-5"), "-5");
        assert_eq!(gap_romaji("+10"), "+10");
        assert_eq!(gap_romaji("$100"), "$100");
        assert_eq!(gap_romaji("¥500"), "¥500");
        assert_eq!(gap_romaji("42%"), "42%");
        assert_eq!(gap_romaji("No.5"), "No.5");
        assert_eq!(gap_romaji("3.14"), "3.14");
        assert_eq!(gap_romaji("３／４"), "３／４");
        assert_eq!(gap_romaji("あ42い"), "a yonjuu ni i");
        assert!(!needs_space("【", "juuyou"));
        assert!(!needs_space("[", "juuyou"));
        assert!(needs_space("neko", "【"));
        assert!(needs_space("】", "oshirase"));
    }

    #[test]
    fn query_parsing_and_matching() {
        assert!(parse_query_variants("tōkyō").contains(&"とうきょう".to_owned()));
        assert!(parse_query_variants("ōkii").contains(&"おおきい".to_owned()));
        assert!(parse_query_variants("ōkii").contains(&"おうきい".to_owned()));
        assert_eq!(parse_query_primary("shimbun").as_deref(), Some("しんぶん"));
        assert_eq!(parse_query_primary("tempura").as_deref(), Some("てんぷら"));
        assert_eq!(parse_query_primary("sempai").as_deref(), Some("せんぱい"));
        assert_eq!(parse_query_primary("kombini").as_deref(), Some("こんびに"));
        assert_eq!(parse_query_primary("ammari").as_deref(), Some("あんまり"));
        assert_eq!(parse_query_primary("mama").as_deref(), Some("まま"));
        assert!(parse_query_variants("ki o tsukeru").contains(&"きをつける".to_owned()));
        assert!(parse_query_variants("konnichiwa").contains(&"こんにちは".to_owned()));
        assert!(matches_reading("こんや", "konya"));
        assert!(matches_reading("こんや", "kon'ya"));
        assert!(matches_reading_exact("こんにちは", "konnichiwa"));
        assert!(matches_reading_exact("しんぶん", "shimbun"));
        assert!(matches_reading_exact("とうきょう", "tōkyō"));
        assert!(matches_reading_exact("おおきい", "ōkii"));
    }
}

