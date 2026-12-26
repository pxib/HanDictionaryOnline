use super::*;
use egui::{FontId, Galley};
use std::{collections::HashMap, ops::Range, sync::mpsc};

struct SentenceWord {
    range: Range<usize>,
    word: Word,
    reading: String,
    ruby: Vec<(Range<usize>, String)>,
    roman: String,
}

type Words = Vec<SentenceWord>;

const RUBY_SIZE: f32 = 13.;

fn sentence_ruby(surface: &str, word: &Word) -> Vec<(Range<usize>, String)> {
    use crate::conjugation;
    use wana_kana::IsJapaneseChar;

    if !surface.chars().any(|ch| ch.is_kanji() || ch == '々') {
        return Vec::new();
    }
    let reading = if surface == word.term
        || (word.reading == "ありがとうございました"
            && matches!(surface, "有難う御座いました" | "ありがとう御座いました"))
        || (surface.contains(|ch: char| ch.is_ascii_digit())
            && dictionary::normalize(surface) == dictionary::normalize(&word.term))
    {
        Some(word.reading.clone())
    } else {
        crate::reference::conjugated_reading(surface, word)
    };

    let mut offset = 0;
    if let Some(reading) = reading {
        return ruby_parts(surface, &reading)
            .into_iter()
            .filter_map(|(base, ruby)| {
                let range = offset..offset + base.chars().count();
                offset = range.end;
                (!ruby.is_empty()).then_some((range, ruby))
            })
            .collect();
    }

    // Longer constructions can retain the dictionary form's kanji readings even
    // when their entire surface is absent from the conjugation charts.
    if word.classes(&word.term) & conjugation::Class::Kuru.bit() != 0 {
        return Vec::new();
    }
    let mut remaining = surface;
    ruby_parts(&word.term, &word.reading)
        .into_iter()
        .filter(|(base, ruby)| {
            !ruby.is_empty() && base.chars().all(|ch| ch.is_kanji() || ch == '々')
        })
        .filter_map(|(base, ruby)| {
            let index = remaining.find(base)?;
            let start = offset + remaining[..index].chars().count();
            let end = start + base.chars().count();
            remaining = &remaining[index + base.len()..];
            offset = end;
            Some((start..end, ruby))
        })
        .collect()
}

fn lookup(sentence: &str) -> Words {
    crate::reference::sentence_words(sentence)
        .into_iter()
        .map(|(range, word)| {
            let surface: String = sentence
                .chars()
                .skip(range.start)
                .take(range.len())
                .collect();
            let ruby = sentence_ruby(&surface, &word);
            let reading = surface_reading(&surface, &ruby);
            let roman = sentence_word_romaji(&surface, &word, &reading);
            let ruby = ruby
                .into_iter()
                .map(|(part, reading)| (range.start + part.start..range.start + part.end, reading))
                .collect();
            SentenceWord {
                range,
                word,
                reading,
                ruby,
                roman,
            }
        })
        .collect()
}

fn surface_reading(surface: &str, ruby: &[(Range<usize>, String)]) -> String {
    let chars: Vec<_> = surface.chars().collect();
    let mut reading = String::new();
    let mut cursor = 0;
    for (range, kana) in ruby {
        reading.extend(&chars[cursor..range.start]);
        reading.push_str(kana);
        cursor = range.end;
    }
    reading.extend(&chars[cursor..]);
    reading
}

fn sentence_word_romaji(surface: &str, word: &Word, reading: &str) -> String {
    use wana_kana::ConvertJapanese;
    if word.pos.iter().any(|pos| pos == "prt") {
        match surface {
            "は" => return "wa".into(),
            "へ" => return "e".into(),
            "を" => return "o".into(),
            _ => {}
        }
    }
    if word.inflection.is_some()
        && let Some(stem) = surface.strip_suffix("ください").or_else(|| surface.strip_suffix("下さい"))
        && stem.ends_with(['て', 'で'])
        && let Some(base) = reading.strip_suffix("ください")
    {
        return format!("{} kudasai", crate::reference::segmented_romaji(stem, base));
    }
    // The dictionary also lists complete copula/question combinations.
    if let Some(particle @ ('か' | 'ね' | 'よ')) = surface.chars().last()
        && let Some(stem) = surface.strip_suffix(particle)
        && let Some(sound) = reading.strip_suffix(particle)
    {
        for ending in [
            "です",
            "でした",
            "でしょう",
            "だ",
            "だった",
            "だろう",
            "ます",
            "ました",
            "ません",
        ] {
            if let (Some(base), Some(kana)) =
                (stem.strip_suffix(ending), sound.strip_suffix(ending))
                && (base.is_empty() || word.pos.iter().any(|p| p == "exp"))
            {
                let mut parts = Vec::new();
                if !base.is_empty() {
                    parts.push(crate::reference::segmented_romaji(base, kana));
                }
                parts.push(ending.to_romaji());
                parts.push(particle.to_string().to_romaji());
                return parts.join(" ");
            }
        }
    }
    // Adverbial forms such as 元気に and 一緒に retain a separate に
    // in romaji even if they are linked as one dictionary entry.
    if let (Some(base), Some(base_reading)) =
        (surface.strip_suffix('に'), reading.strip_suffix('に'))
        && crate::reference::local_matches(base).iter().any(|root| {
            root.term == base
                && root.reading == base_reading
                && root
                    .pos
                    .iter()
                    .any(|pos| matches!(pos.as_str(), "adj-na" | "n" | "pn"))
        })
    {
        return format!(
            "{} ni",
            crate::reference::segmented_romaji(base, base_reading)
        );
    }
    crate::reference::segmented_romaji(surface, reading)
}

fn integer_romaji(digits: &str) -> String {
    let mut parts = Vec::new();
    for (group, chunk) in digits.as_bytes().rchunks(4).enumerate() {
        let mut value = String::new();
        for (place, &digit) in chunk.iter().rev().enumerate().rev() {
            let number = ["", "ichi", "ni", "san", "yon", "go", "roku", "nana", "hachi", "kyuu"]
                [(digit - b'0') as usize];
            if digit != b'0' && !value.is_empty() {
                value.push(' ');
            }
            match (place, digit) {
                (_, b'0') => continue,
                (2, b'3') => value.push_str("sanbyaku"),
                (2, b'6') => value.push_str("roppyaku"),
                (2, b'8') => value.push_str("happyaku"),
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
            value.push_str(["", "man", "oku", "chou"][group]);
            parts.push(value);
        }
    }
    if parts.is_empty() {
        return "zero".into();
    }
    parts.reverse();
    parts.join(" ")
}

fn gap_romaji(gap: &str) -> String {
    use wana_kana::ConvertJapanese;
    let mut result = String::new();
    let mut rest = gap;
    let digit = |c: char| c.is_ascii_digit() || ('０'..='９').contains(&c);
    // Keep decimal fractions, grouped digits, dates and identifiers intact.
    let attached = |first: Option<char>, second: Option<char>| match first {
        Some('.' | ',' | '．' | '，' | '-' | ':' | '：' | '/') => second.is_some_and(digit),
        Some(c) => c.is_ascii_alphabetic() || c == '_',
        None => false,
    };
    while let Some(index) = rest.find(digit) {
        let (before, tail) = rest.split_at(index);
        result.push_str(&before.to_romaji());
        let end = tail.find(|c: char| !digit(c)).unwrap_or(tail.len());
        let (raw, after) = tail.split_at(end);
        let digits = dictionary::normalize(raw);
        let mut left = gap[..gap.len() - tail.len()].chars().rev();
        let mut right = after.chars();
        if digits.len() <= 16
            && (digits.len() == 1 || !digits.starts_with('0'))
            && !attached(left.next(), left.next())
            && !attached(right.next(), right.next())
        {
            result.push_str(&integer_romaji(&digits));
        } else {
            result.push_str(raw);
        }
        rest = after;
    }
    result.push_str(&rest.to_romaji());
    result
}

fn romaji_parts(sentence: &str, words: &[SentenceWord]) -> Vec<(String, Range<usize>)> {

    let chars: Vec<_> = sentence.chars().collect();
    let mut cursor = 0;
    let mut parts = Vec::with_capacity(words.len().saturating_mul(2) + 1);
    for word in words {
        if cursor < word.range.start {
            let gap: String = chars[cursor..word.range.start].iter().collect();
            parts.push((gap_romaji(&gap), cursor..word.range.start));
        }
        parts.push((word.roman.clone(), word.range.clone()));
        cursor = word.range.end;
    }
    if cursor < chars.len() {
        let gap: String = chars[cursor..].iter().collect();
        parts.push((gap_romaji(&gap), cursor..chars.len()));
    }
    parts
}

fn romaji_needs_space(previous: &str, value: &str) -> bool {
    previous.ends_with(|c: char| {
        !c.is_whitespace() && !matches!(c, '(' | '「' | '『' | '（' | '‘' | '“')
    })
        && value.starts_with(|c: char| {
            c.is_alphanumeric() || matches!(c, '「' | '『' | '(' | '（' | '‘' | '“')
        })
}

fn sentence_romaji(sentence: &str, words: &[SentenceWord]) -> String {
    let mut text = String::new();
    for (value, _) in romaji_parts(sentence, words) {
        if value.is_empty() {
            continue;
        }
        if romaji_needs_space(&text, &value) {
            text.push(' ');
        }
        text.push_str(&value);
    }
    text
}

fn romaji_job(
    sentence: &str,
    words: &[SentenceWord],
    highlights: &[Range<usize>],
    width: f32,
    size: f32,
) -> egui::text::LayoutJob {
    let mut job = egui::text::LayoutJob::default();
    job.wrap.max_width = width;
    let format = egui::TextFormat::simple(font(size), MUTED);
    for (value, range) in romaji_parts(sentence, words) {
        if value.is_empty() {
            continue;
        }
        if romaji_needs_space(&job.text, &value) {
            job.append(" ", 0., format.clone());
        }
        let mut style = format.clone();
        if highlights
            .iter()
            .any(|focus| focus.start < range.end && range.start < focus.end)
        {
            style.color = RED;
            style.background = PALE;
        }
        job.append(&value, 0., style);
    }
    job
}

fn focus_ranges(sentence: &str, words: Option<&Words>, focus: &Word) -> Vec<Range<usize>> {
    use wana_kana::IsJapaneseChar;

    let mut ranges: Vec<_> = words
        .into_iter()
        .flatten()
        .filter(|entry| {
            entry.word.same(focus)
                // A kana spelling can resolve to a different written form of
                // the same word (e.g. あなた to 貴方 instead of 貴女).
                || (entry.word.reading == focus.reading
                    && !focus.reading.is_empty()
                    && sentence
                        .chars()
                        .skip(entry.range.start)
                        .take(entry.range.len())
                        .eq(focus.reading.chars())
                    && (focus.pos.is_empty()
                        || entry.word.pos.iter().any(|pos| focus.pos.contains(pos))))
        })
        .map(|entry| entry.range.clone())
        .collect();
    if focus.term.is_empty() {
        return ranges;
    }
    let kanji = |ch: char| ch.is_kanji() || ch == '々';
    for (byte, term) in sentence.match_indices(&focus.term) {
        let left = &sentence[..byte];
        let right = &sentence[byte + term.len()..];
        let start = left.chars().count();
        let end = start + term.chars().count();
        if (term.starts_with(kanji) && left.ends_with(kanji))
            || (term.ends_with(kanji) && right.starts_with(kanji))
            || words.into_iter().flatten().any(|entry| {
                entry.range.start < start && start < entry.range.end
                    || entry.range.start < end && end < entry.range.end
            })
        {
            continue;
        }
        ranges.push(start..end);
    }
    ranges
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn standalone_numbers() {
        if !crate::reference::available() {
            return;
        }
        for (sentence, expected) in [
            ("0", "zero"),
            ("７", "nana"),
            ("答えは42です。", "kotae wa yonjuu ni desu."),
            ("３６８０", "sanzen roppyaku hachijuu"),
            ("8300", "hassen sanbyaku"),
            ("10001", "ichiman ichi"),
            ("3時です。", "sanji desu."),
            ("007", "007"),
            ("A42", "A42"),
            ("3.14", "3.14"),
        ] {
            assert_eq!(sentence_romaji(sentence, &lookup(sentence)), expected, "{sentence}");
        }
    }

    #[test]
    fn quoted_katakana_name() {
        if !crate::reference::available() {
            return;
        }
        let sentence = "「みんなひと休みしようぜ」とジョンは言った。";
        let words = lookup(sentence);
        assert_eq!(
            sentence_romaji(sentence, &words),
            "‘minna hitoyasumi shiyou ze’ to jon wa itta."
        );
    }

    #[test]
    fn romaji_suru_constructions() {
        if !crate::reference::available() {
            return;
        }
        let sentence = "異論がなければここで会を閉じることにしよう。";
        assert_eq!(
            sentence_romaji(sentence, &lookup(sentence)),
            "iron ga nakereba koko de kai o tojiru koto ni shiyou."
        );
        for (prefix, roman) in [("ことに", "koto ni"), ("ように", "you ni")] {
            for (ending, expected) in [
                ("する", "suru"),
                ("した", "shita"),
                ("しない", "shinai"),
                ("しなかった", "shinakatta"),
                ("します", "shimasu"),
                ("しました", "shimashita"),
                ("しません", "shimasen"),
                ("しませんでした", "shimasen deshita"),
                ("しよう", "shiyou"),
                ("しましょう", "shimashou"),
            ] {
                let sentence = format!("閉じる{prefix}{ending}。");
                assert_eq!(
                    sentence_romaji(&sentence, &lookup(&sentence)),
                    format!("tojiru {roman} {expected}."),
                    "{sentence}"
                );
            }
        }
    }

    #[test]
    fn compound_and_request_spacing() {
        if !crate::reference::available() {
            return;
        }
        let sentence = "実家を守ってくれて有難う御座います。新型コロナウイルスに感染しないよう気をつけて下さい。";
        let words = lookup(sentence);
        assert_eq!(
            sentence_romaji(sentence, &words),
            "jikka o mamotte kurete arigatou gozaimasu. shingata korona uirusu ni kansen shinai you ki o tsukete kudasai."
        );
    }

    #[test]
    fn polite_thanks_links() {
        if !crate::reference::available() {
            return;
        }
        let words = lookup("チョコレートを有難う御座いました。");
        let thanks = words.iter().find(|word| word.range == (7..16)).unwrap();
        assert_eq!(thanks.reading, "ありがとうございました");
        assert_eq!(
            thanks.ruby,
            vec![(7..9, "ありがと".into()), (10..12, "ござ".into())]
        );
    }

    #[test]
    fn contextual_readings_and_particle_boundaries() {
        let mut failures = Vec::new();
        for (sentence, expected) in [
            ("日本語がお上手ですね。", "nihongo ga ojouzu desu ne."),
            (
                "日本語には敬語があります。",
                "nihongo ni wa keigo ga arimasu.",
            ),
            ("歌がお上手です。", "uta ga ojouzu desu."),
            ("私がお金を払う。", "watashi ga okane o harau."),
            ("母にお茶を出す。", "haha ni ocha o dasu."),
            ("今日はいい天気ですね。", "kyou wa ii tenki desu ne."),
            (
                "こんにちは、私は学生です。",
                "konnichiwa, watashi wa gakusei desu.",
            ),
            ("今晩は寒いです。", "konban wa samui desu."),
            ("こんばんは。", "konbanwa."),
            ("これは私の本です。", "kore wa watashi no hon desu."),
            (
                "彼は今何をしていますか？",
                "kare wa ima nani o shite imasu ka?",
            ),
            ("何ですか？", "nan desu ka?"),
            ("何時に帰りますか。", "nanji ni kaerimasu ka."),
            ("今は午後3時です。", "ima wa gogo sanji desu."),
            ("４時に起きる。", "yoji ni okiru."),
            ("今日は一月一日です。", "kyou wa ichigatsu tsuitachi desu."),
            ("一日中雨だった。", "ichinichijuu ame datta."),
            (
                "東京に行ったことがあります。",
                "toukyou ni itta koto ga arimasu.",
            ),
            ("実験を行った。", "jikken o okonatta."),
            ("お腹が空いた。", "onaka ga suita."),
            ("席が空いた。", "seki ga aita."),
            (
                "この本は面白かったです。",
                "kono hon wa omoshirokatta desu.",
            ),
            (
                "彼は明日来ると思います。",
                "kare wa ashita kuru to omoimasu.",
            ),
            (
                "子供たちは公園で遊んでいます。",
                "kodomotachi wa kouen de asonde imasu.",
            ),
            ("お元気ですか。", "ogenki desu ka."),
        ] {
            let words = lookup(sentence);
            let actual = romaji_job(sentence, &words, &[], 600., 14.).text;
            let copied = sentence_romaji(sentence, &words);
            if actual != expected {
                failures.push(format!("rendered {sentence} {actual} != {expected}"));
            }
            if copied != expected {
                failures.push(format!("copied {sentence} {copied} != {expected}"));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn subject_particle_and_honorific_have_separate_word_links() {
        let sentence = "日本語がお上手ですね。";
        let words = lookup(sentence);
        let particle = &words[1];
        assert_eq!(particle.range, 3..4);
        assert_eq!(particle.word.term, "が");
        assert!(particle.word.pos.iter().any(|pos| pos == "prt"));
        let adjective = &words[2];
        assert_eq!(adjective.range, 4..7);
        assert_eq!(adjective.word.term, "お上手");
        assert_eq!(adjective.reading, "おじょうず");
        assert_eq!(adjective.ruby, vec![(5..7, "じょうず".into())]);
        assert!(!words.iter().any(|entry| entry.word.term == "顔"));
        let smile = lookup("彼の笑顔。");
        assert!(smile.iter().any(|entry| entry.word.term == "笑顔"));
    }

    #[test]
    fn surface_readings_preserve_the_dictionary_links() {
        for (sentence, term, reading) in [
            ("学校へ行った。", "行く", "いった"),
            ("実験を行った。", "行う", "おこなった"),
            ("来ませんでした。", "来る", "きませんでした"),
            ("何をしていますか。", "為る", "して"),
            ("本を読んでいます。", "居る", "います"),
            ("わたしはがくせいです。", "私", "わたし"),
            ("今は午後3時です。", "３時", "さんじ"),
        ] {
            let words = lookup(sentence);
            assert!(
                words
                    .iter()
                    .any(|w| w.word.term == term && w.reading == reading),
                "{sentence}: {:?}",
                words
                    .iter()
                    .map(|w| (&w.word.term, &w.reading))
                    .collect::<Vec<_>>()
            );
        }
    }

    #[test]
    fn focus_highlights_repeated_words_and_inflections() {
        let cat = Word::new("猫", "ねこ", "cat", "Noun");
        assert_eq!(
            focus_ranges("猫と猫が子猫を見た。", None, &cat),
            vec![0..1, 2..3]
        );
        let eat = Word::new("食べる", "たべる", "eat", "Verb");
        let sentence = "魚を食べました。";
        let words = vec![SentenceWord {
            range: 2..7,
            word: eat.clone(),
            reading: "たべました".into(),
            ruby: vec![(2..3, "た".into())],
            roman: "tabemashita".into(),
        }];
        let mut links = SentenceLinks::default();
        links.cache.insert(sentence.into(), words);
        let ctx = Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let layout = links.layout(ui, sentence, font(18.), 600., Some(&eat));
            let job = &layout.rows[0].galley.job;
            let highlighted: String = job
                .sections
                .iter()
                .filter(|section| section.format.background == PALE)
                .map(|section| &job.text[section.byte_range.start.0..section.byte_range.end.0])
                .collect();
            assert_eq!(highlighted, "食べました");
            let prompt = links.layout(ui, sentence, font(18.), 600., None);
            assert!(
                prompt.rows[0]
                    .galley
                    .job
                    .sections
                    .iter()
                    .all(|section| section.format.background != PALE)
            );
        })
        .textures_delta
        .clear();
    }

    #[test]
    fn kana_example_highlights_kanji_headword_and_romaji() {
        let focus = crate::reference::local_matches("貴女")
            .into_iter()
            .find(|word| word.reading == "あなた")
            .unwrap();
        let sentence = "毎晩十分な睡眠をとれば、あなたはずっと気分がよくなるだろう。";
        let words = lookup(sentence);
        let mut links = SentenceLinks::default();
        links.cache.insert(sentence.into(), words);
        let ctx = Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let layout = links.layout(ui, sentence, font(18.), 600., Some(&focus));
            let highlighted: String = layout
                .rows
                .iter()
                .flat_map(|row| {
                    let job = &row.galley.job;
                    job.sections
                        .iter()
                        .filter(|section| section.format.background == PALE)
                        .map(|section| {
                            &job.text[section.byte_range.start.0..section.byte_range.end.0]
                        })
                })
                .collect();
            assert_eq!(highlighted, "あなた");
            let (_, roman) = layout.roman.unwrap();
            let highlighted: String = roman
                .job
                .sections
                .iter()
                .filter(|section| section.format.background == PALE)
                .map(|section| {
                    &roman.job.text[section.byte_range.start.0..section.byte_range.end.0]
                })
                .collect();
            assert_eq!(highlighted, "anata");
        })
        .textures_delta
        .clear();
    }

    #[test]
    fn dictation_accepts_mixed_ruby_and_original_text() {
        let text = "猫が魚を食べました。";
        let mut links = SentenceLinks::default();
        links.cache.insert(text.into(), lookup(text));
        assert!(links.matches_transcript(text, "ねこが魚をたべました"));
        assert!(links.matches_transcript(text, "ネコ が さかなをたべました。"));
        assert!(!links.matches_transcript(text, "ねこがにくをたべました"));
    }

    #[test]
    fn ruby_matches_inflected_spelling() {
        if !crate::reference::available() {
            return;
        }
        let words = lookup("猫が魚を食べました。");
        assert!(
            words
                .iter()
                .any(|entry| entry.ruby.contains(&(0..1, "ねこ".into())))
        );
        assert!(
            words
                .iter()
                .any(|entry| entry.ruby.contains(&(4..5, "た".into())))
        );
        let word = crate::reference::local_matches("来る")
            .into_iter()
            .find(|word| word.reading == "くる")
            .unwrap();
        assert_eq!(sentence_ruby("来ました", &word), vec![(0..1, "き".into())]);
        assert_eq!(sentence_ruby("来ない", &word), vec![(0..1, "こ".into())]);
    }

    #[test]
    fn sentence_romaji_extended_boundaries() {
        assert!(crate::reference::available());
        let mut failures = Vec::new();
        for (sentence, expected) in [
            ("質問に対する答え。", "shitsumon ni taisuru kotae."),
            ("質問に対して答える。", "shitsumon ni taishite kotaeru."),
            ("車がよく通る。", "kuruma ga yoku tooru."),
            (
                "荷物を預かってもらえますか。",
                "nimotsu o azukatte moraemasu ka.",
            ),
            (
                "荷物を預かってももらえますか。",
                "nimotsu o azukatte mo moraemasu ka.",
            ),
            ("手伝ってくれますか。", "tetsudatte kuremasu ka."),
            ("教えていただけますか。", "oshiete itadakemasu ka."),
            ("見てもいいですか。", "mite mo ii desu ka."),
            ("食べてみたい。", "tabete mitai."),
            ("読んでおいてください。", "yonde oite kudasai."),
            ("忘れてしまった。", "wasurete shimatta."),
            ("使ってみてください。", "tsukatte mite kudasai."),
            ("駅まで歩いていく。", "eki made aruite iku."),
            ("明日はもう来ない。", "ashita wa mou konai."),
            ("猫がすぐ逃げた。", "neko ga sugu nigeta."),
            ("私はいつも忙しい。", "watashi wa itsumo isogashii."),
            ("友達とよく話す。", "tomodachi to yoku hanasu."),
            ("雨が降っていた。", "ame ga futte ita."),
            ("彼女は笑っている。", "kanojo wa waratte iru."),
            ("日本について調べる。", "nihon ni tsuite shiraberu."),
            ("仕事によって違う。", "shigoto ni yotte chigau."),
            ("母のために作る。", "haha no tame ni tsukuru."),
            ("仕事をすることができる。", "shigoto o suru koto ga dekiru."),
            ("行かなければならない。", "ikanakereba naranai."),
            ("ここから始める。", "koko kara hajimeru."),
            ("車で帰る。", "kuruma de kaeru."),
            ("車があまり通らない。", "kuruma ga amari tooranai."),
            ("少し待ってください。", "sukoshi matte kudasai."),
            ("忘れないでください。", "wasurenaide kudasai."),
            ("雑誌を貸してあげる。", "zasshi o kashite ageru."),
            ("窓を開けておく。", "mado o akete oku."),
            ("もう食べてしまいました。", "mou tabete shimaimashita."),
            ("電話してくれてありがとう。", "denwa shite kurete arigatou."),
            ("説明してもらいました。", "setsumei shite moraimashita."),
            ("明日に向けて準備する。", "ashita ni mukete junbi suru."),
            ("健康のために歩く。", "kenkou no tame ni aruku."),
            ("学校ではよく走る。", "gakkou de wa yoku hashiru."),
            ("犬がいつも吠える。", "inu ga itsumo hoeru."),
            ("桃を食べる。", "momo o taberu."),
            ("我欲を捨てる。", "gayoku o suteru."),
            ("もうすぐ着く。", "mou sugu tsuku."),
            ("一緒に行きましょうか。", "issho ni ikimashou ka."),
        ] {
            let words = lookup(sentence);
            let job = romaji_job(sentence, &words, &[], 600., 14.);
            if job.text != expected {
                failures.push(format!(
                    "{sentence}: {} != {expected}; {:?}",
                    job.text,
                    words
                        .iter()
                        .map(|w| (&w.word.term, &w.roman, w.word.inflection.is_some()))
                        .collect::<Vec<_>>()
                ));
            }
        }
        assert!(failures.is_empty(), "{}", failures.join("\n"));
    }

    #[test]
    fn sentence_romaji_particle_boundaries() {
        assert!(crate::reference::available());
        for (sentence, expected) in [
            (
                "学校生活は楽しい思い出のひとつになるだろう。",
                "gakkou seikatsu wa tanoshii omoide no hitotsu ni naru darou.",
            ),
            ("先生になる。", "sensei ni naru."),
            ("元気になった。", "genki ni natta."),
            ("学校に行く。", "gakkou ni iku."),
            ("学校へ行く。", "gakkou e iku."),
            ("新聞を読む。", "shinbun o yomu."),
            ("猫がいる。", "neko ga iru."),
            ("時間がある。", "jikan ga aru."),
            ("家にいる。", "ie ni iru."),
            ("ここにある。", "koko ni aru."),
            ("魚を食べる。", "sakana o taberu."),
            ("友達と話す。", "tomodachi to hanasu."),
            ("一緒に寝る。", "issho ni neru."),
            ("静かにする。", "shizuka ni suru."),
            ("先生になりたい。", "sensei ni naritai."),
            ("猫がいない。", "neko ga inai."),
            ("家にいた。", "ie ni ita."),
            ("友達といる。", "tomodachi to iru."),
            ("学校にいく。", "gakkou ni iku."),
            ("猫はいる。", "neko wa iru."),
            ("猫もいる。", "neko mo iru."),
            ("学校の近くにある。", "gakkou no chikaku ni aru."),
            ("猫に似ている。", "neko ni nite iru."),
            ("はいる。", "hairu."),
            ("にる。", "niru."),
            ("本当にありがとう。", "hontou ni arigatou."),
            (
                "ありがとう。また、次の日にくるようにします。",
                "arigatou. mata, tsugi no hi ni kuru you ni shimasu.",
            ),
        ] {
            let words = lookup(sentence);
            let job = romaji_job(sentence, &words, &[], 600., 14.);
            assert_eq!(job.text, expected, "{sentence}");
        }
    }

    #[test]
    fn example_romaji_uses_inflected_readings_and_respects_setting() {
        if !crate::reference::available() {
            return;
        }
        let sentence = "猫が魚を食べました。";
        let eat = Word::new("食べる", "たべる", "eat", "Verb");
        let mut links = SentenceLinks::default();
        links.cache.insert(sentence.into(), lookup(sentence));
        let ctx = Context::default();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let layout = links.layout(ui, sentence, font(18.), 600., Some(&eat));
            let (_, roman) = layout.roman.unwrap();
            assert_eq!(roman.text(), "neko ga sakana o tabemashita.");
            assert!(roman.job.sections.iter().any(|section| {
                section.format.background == PALE
                    && &roman.job.text[section.byte_range.start.0..section.byte_range.end.0]
                        == "tabemashita"
            }));
            assert!(
                links
                    .layout(ui, sentence, font(18.), 600., None)
                    .roman
                    .is_none()
            );
            set_show_romaji(ui.ctx(), false);
            assert!(
                links
                    .layout(ui, sentence, font(18.), 600., Some(&eat))
                    .roman
                    .is_none()
            );
        })
        .textures_delta
        .clear();
    }

    #[test]
    fn topic_particle_is_highlighted_and_pronounced_wa() {
        if !crate::reference::available() {
            return;
        }
        let focus = crate::reference::local_matches("は")
            .into_iter()
            .find(|word| word.pos.iter().any(|pos| pos == "prt"))
            .unwrap();
        for (sentence, expected, occurrences) in [
            ("あの犬はしっぽが短い。", "ano inu wa shippo ga mijikai.", 1),
            ("私ははしを使う。", "watashi wa hashi o tsukau.", 1),
            (
                "かぜには大食、熱には小食。",
                "kaze ni wa taishoku, netsu ni wa shoushoku.",
                2,
            ),
        ] {
            let words = lookup(sentence);
            let highlights = focus_ranges(sentence, Some(&words), &focus);
            let job = romaji_job(sentence, &words, &highlights, 600., 14.);
            assert_eq!(job.text, expected);
            let highlighted: Vec<_> = job
                .sections
                .iter()
                .filter(|section| section.format.background == PALE)
                .map(|section| &job.text[section.byte_range.start.0..section.byte_range.end.0])
                .collect();
            assert_eq!(highlighted, vec!["wa"; occurrences]);
        }
    }

    #[test]
    fn ruby_layout_reserves_collision_free_space_and_compact_height() {
        let ctx = Context::default();
        let mut links = SentenceLinks::default();
        let sentence = "月の光が湖を照らしていた。";
        if !crate::reference::available() {
            return;
        }
        links.cache.insert(sentence.into(), lookup(sentence));
        ctx.run_ui(egui::RawInput::default(), |ui| {
            setup(ui.ctx());
        })
        .textures_delta
        .clear();
        ctx.run_ui(egui::RawInput::default(), |ui| {
            let layout = links.layout(ui, sentence, font(18.), 600., None);
            assert_eq!(layout.rows.len(), 1);
            let row = &layout.rows[0];
            assert!(row.ruby.len() >= 4);
            assert_eq!(layout.size.y, row.base_y + row.galley.size().y);
            for pair in row.ruby.windows(2) {
                assert!(pair[0].0 + pair[0].1.size().x + 3. <= pair[1].0);
            }
            let glyphs = &row.galley.rows[0].glyphs;
            for ((range, _), (x, ruby)) in links.cache[sentence]
                .iter()
                .flat_map(|word| &word.ruby)
                .zip(&row.ruby)
            {
                let left = glyphs[range.start].pos.x;
                let right = glyphs[range.end - 1].max_x();
                assert!(
                    (x + ruby.size().x / 2. - (left + right) / 2.).abs() < 2.,
                    "Misaligned ruby: {}",
                    ruby.text()
                );
            }
            assert!(
                row.ruby
                    .iter()
                    .all(|(_, ruby)| ruby.job.sections[0].format.font_id.size == RUBY_SIZE)
            );
            let wrapped = links.layout(ui, sentence, font(18.), 95., None);
            assert!(wrapped.rows.len() > 1);
            assert_eq!(
                wrapped
                    .rows
                    .iter()
                    .map(|row| row.galley.text())
                    .collect::<String>(),
                sentence
            );
            assert_eq!(
                wrapped.rows.iter().map(|row| row.ruby.len()).sum::<usize>(),
                row.ruby.len()
            );
            for row in &wrapped.rows {
                assert!(
                    row.ruby
                        .iter()
                        .all(|(x, ruby)| *x >= 0. && x + ruby.size().x <= 95.)
                );
            }
        })
        .textures_delta
        .clear();
    }
}

#[derive(Default)]
pub(super) struct SentenceLinks {
    cache: HashMap<String, Words>,
    pending: Option<(String, mpsc::Receiver<Words>)>,
}

pub(super) struct SentenceLayout {
    sentence: String,
    rows: Vec<SentenceRow>,
    roman: Option<(f32, std::sync::Arc<Galley>)>,
    pub size: egui::Vec2,
}

struct SentenceRow {
    offset: usize,
    galley: std::sync::Arc<Galley>,
    base_y: f32,
    ruby: Vec<(f32, std::sync::Arc<Galley>)>,
}

impl SentenceLayout {
    pub fn first_base_center(&self) -> f32 {
        self.rows
            .first()
            .map_or(0., |row| row.base_y + row.galley.size().y / 2.)
    }
}

struct Part<'a> {
    text: &'a str,
    highlighted: bool,
    width: f32,
    padding: f32,
    ruby: Option<std::sync::Arc<Galley>>,
}

fn layout_row(
    ui: &Ui,
    parts: &[Part<'_>],
    format: &egui::TextFormat,
    offset: usize,
    y: f32,
    pending_ruby_height: f32,
) -> (SentenceRow, egui::Vec2) {
    let mut job = egui::text::LayoutJob::default();
    let mut trailing = 0.;
    let mut x = 0.;
    let mut ruby = Vec::new();
    let mut ruby_height = pending_ruby_height;
    for part in parts {
        let mut format = format.clone();
        if part.highlighted {
            format.color = RED;
            format.background = PALE;
        }
        job.append(part.text, trailing + part.padding, format);
        if let Some(reading) = &part.ruby {
            ruby.push((x + (part.width - reading.size().x) / 2., reading.clone()));
            ruby_height = ruby_height.max(reading.size().y + 1.);
        }
        x += part.width;
        trailing = part.padding;
    }
    let galley = ui.painter().layout_job(job);
    let size = vec2(
        x.max(galley.size().x + trailing),
        ruby_height + galley.size().y,
    );
    (
        SentenceRow {
            offset,
            galley,
            base_y: y + ruby_height,
            ruby,
        },
        size,
    )
}

fn word_preview(response: &egui::Response, sentence: Rect, word: &Word) {
    use egui::{RichText, Tooltip, emath::RectAlign};

    let mut tooltip = Tooltip::for_enabled(response);
    if !tooltip.popup.is_open() {
        return;
    }
    // Keep the popup aligned to the word horizontally, but clear the
    // furigana above the sentence and the romaji below it.
    let mut anchor = response.interact_rect;
    anchor.min.y = sentence.top();
    anchor.max.y = sentence.bottom();
    if let Some(transform) = response.ctx.layer_transform_to_global(response.layer_id) {
        anchor = transform * anchor;
    }
    let frame = Frame::popup(&response.ctx.global_style())
        .fill(WHITE)
        .stroke(Stroke::new(1., LINE))
        .corner_radius(10)
        .inner_margin(12);
    tooltip.popup = tooltip
        .popup
        .anchor(anchor)
        .align(RectAlign::TOP_START)
        .frame(frame);
    tooltip.gap(7.).width(320.).show(|ui| {
        ui.spacing_mut().item_spacing = vec2(8., 4.);
        ui.horizontal_wrapped(|ui| {
            ui.label(RichText::new(&word.term).font(jp(22.)).color(INK));
            if word.reading != word.term && !word.reading.is_empty() {
                ui.label(RichText::new(&word.reading).font(jp(15.)).color(MUTED));
            }
            if !word.kind.is_empty() {
                ui.label(RichText::new(&word.kind).font(bold(13.)).color(GREEN));
            }
        });
        for meaning in word.meanings.iter().take(3) {
            ui.label(RichText::new(meaning).font(font(15.)).color(INK));
        }
        ui.label(
            RichText::new("Click to open word page")
                .font(font(12.))
                .color(MUTED),
        );
    });
}

impl SentenceLinks {
    pub(super) fn vocabulary(
        &self,
        sentence: &str,
    ) -> impl Iterator<Item = (Range<usize>, &Word, &str)> {
        self.cache
            .get(sentence)
            .into_iter()
            .flatten()
            .map(|entry| (entry.range.clone(), &entry.word, entry.reading.as_str()))
    }

    /// Accept the original spelling or the displayed kana for each ruby span.
    /// A missing or ambiguous reading simply leaves the learner to compare.
    pub(super) fn matches_transcript(&self, sentence: &str, input: &str) -> bool {
        use crate::sentences::normalize;
        let normalized = normalize(input);
        if normalize(sentence) == normalized {
            return true;
        }
        let Some(words) = self.cache.get(sentence) else {
            return false;
        };
        let mut rest = normalized.as_str();
        let chars: Vec<_> = sentence.chars().collect();
        let mut cursor = 0;
        for (range, ruby) in words.iter().flat_map(|w| &w.ruby) {
            let prefix = normalize(&chars[cursor..range.start].iter().collect::<String>());
            let written = normalize(&chars[range.clone()].iter().collect::<String>());
            let Some(tail) = rest.strip_prefix(&prefix) else {
                return false;
            };
            let Some(tail) = tail
                .strip_prefix(&written)
                .or_else(|| tail.strip_prefix(&normalize(ruby)))
            else {
                return false;
            };
            rest = tail;
            cursor = range.end;
        }
        rest == normalize(&chars[cursor..].iter().collect::<String>())
    }

    fn poll(&mut self) {
        if let Some((sentence, pending)) = &self.pending {
            match pending.try_recv() {
                Ok(words) => {
                    if self.cache.len() >= 128 {
                        self.cache.clear();
                    }
                    self.cache.insert(sentence.clone(), words);
                    self.pending = None;
                }
                Err(mpsc::TryRecvError::Disconnected) => self.pending = None,
                Err(mpsc::TryRecvError::Empty) => {}
            }
        }
    }

    /// Convert a sentence with the same contextual readings used by its
    /// rendered romaji line.
    pub(super) fn romaji(&mut self, sentence: &str) -> String {
        self.poll();
        if let Some(words) = self.cache.get(sentence) {
            return sentence_romaji(sentence, words);
        }

        let words = lookup(sentence);
        let romaji = sentence_romaji(sentence, &words);
        if self.cache.len() >= 128 {
            self.cache.clear();
        }
        self.cache.insert(sentence.to_owned(), words);
        romaji
    }

    /// Start the same lookup used by the renderer without displaying the
    /// Japanese transcript during a listening question.
    pub(super) fn prepare(&mut self, ctx: &Context, sentence: &str) -> bool {
        self.poll();
        if !crate::reference::available() || self.cache.contains_key(sentence) {
            return true;
        }
        if self.pending.is_none() {
            let (send, receive) = mpsc::channel();
            let query = sentence.to_owned();
            let ctx = ctx.clone();
            std::thread::spawn(move || {
                let _ = send.send(lookup(&query));
                ctx.request_repaint();
            });
            self.pending = Some((sentence.to_owned(), receive));
        }
        false
    }

    pub(super) fn layout(
        &mut self,
        ui: &Ui,
        sentence: &str,
        base_font: FontId,
        width: f32,
        focus: Option<&Word>,
    ) -> SentenceLayout {
        self.layout_with_romaji(ui, sentence, base_font, width, focus, focus.is_some())
    }

    pub(super) fn layout_with_romaji(
        &mut self,
        ui: &Ui,
        sentence: &str,
        base_font: FontId,
        width: f32,
        focus: Option<&Word>,
        include_romaji: bool,
    ) -> SentenceLayout {
        self.poll();
        use wana_kana::IsJapaneseChar;
        let words = self.cache.get(sentence);
        let highlights = focus.map_or_else(Vec::new, |word| focus_ranges(sentence, words, word));
        let annotations = self
            .cache
            .get(sentence)
            .into_iter()
            .flatten()
            .flat_map(|entry| &entry.ruby)
            .collect::<Vec<_>>();
        let reserve_ruby = !self.cache.contains_key(sentence) && crate::reference::available();
        let ruby_height = ui
            .painter()
            .layout_no_wrap("あ".into(), font(RUBY_SIZE), RED)
            .size()
            .y
            + 1.;
        let mut boundaries: Vec<usize> = sentence.char_indices().map(|(index, _)| index).collect();
        boundaries.push(sentence.len());
        let mut parts = Vec::new();
        let mut index = 0;
        let mut annotation_index = 0;
        let mut rows = Vec::new();
        let mut size = egui::Vec2::ZERO;
        let format = egui::TextFormat::simple(base_font.clone(), INK);
        let mut row_offset = 0;
        let mut row_width = 0.;
        let pending_height = |parts: &[Part<'_>]| {
            if reserve_ruby
                && parts
                    .iter()
                    .any(|part| part.text.chars().any(|c| c.is_kanji()))
            {
                ruby_height
            } else {
                0.
            }
        };
        while index + 1 < boundaries.len() {
            let annotation = annotations
                .get(annotation_index)
                .filter(|(range, _)| range.start == index);
            let end = annotation.map_or(index + 1, |(range, _)| range.end);
            let text = &sentence[boundaries[index]..boundaries[end]];
            let ruby = annotation.map(|(_, reading)| {
                ui.painter()
                    .layout_no_wrap(reading.clone(), font(RUBY_SIZE), RED)
            });
            let base_width = ui
                .painter()
                .layout_no_wrap(text.to_owned(), base_font.clone(), INK)
                .size()
                .x;
            let part_width = ruby
                .as_ref()
                .map_or(base_width, |reading| base_width.max(reading.size().x + 4.));
            if !parts.is_empty() && (text == "\n" || row_width + part_width > width) {
                let (row, row_size) = layout_row(
                    ui,
                    &parts,
                    &format,
                    row_offset,
                    size.y,
                    pending_height(&parts),
                );
                rows.push(row);
                size.x = size.x.max(row_size.x);
                size.y += row_size.y + 2.;
                parts.clear();
                row_offset = index;
                row_width = 0.;
            }
            if text == "\n" {
                row_offset = end;
            } else {
                parts.push(Part {
                    text,
                    highlighted: highlights
                        .iter()
                        .any(|range| range.start < end && index < range.end),
                    width: part_width,
                    padding: (part_width - base_width) / 2.,
                    ruby,
                });
                row_width += part_width;
            }
            if annotation.is_some() {
                annotation_index += 1;
            }
            index = end;
        }
        if !parts.is_empty() {
            let (row, row_size) = layout_row(
                ui,
                &parts,
                &format,
                row_offset,
                size.y,
                pending_height(&parts),
            );
            rows.push(row);
            size.x = size.x.max(row_size.x);
            size.y += row_size.y;
        }
        let show_romaji = ui.ctx().data(|d| {
            d.get_temp::<bool>(Id::unique("show_romaji"))
                .unwrap_or(true)
        });
        let roman = if include_romaji && show_romaji {
            let job = words
                .map(|words| {
                    romaji_job(
                        sentence,
                        words,
                        &highlights,
                        width,
                        (base_font.size * 0.7).max(12.),
                    )
                })
                .or_else(|| {
                    (!crate::reference::available()
                        && !sentence.chars().any(|ch| ch.is_kanji() || ch == '々'))
                    .then(|| romaji_job(sentence, &[], &[], width, (base_font.size * 0.7).max(12.)))
                });
            job.filter(|job| job.text != sentence && !job.text.trim().is_empty())
                .map(|job| {
                    let galley = ui.painter().layout_job(job);
                    let y = size.y + 3.;
                    size.y = y + galley.size().y;
                    (y, galley)
                })
        } else {
            None
        };
        SentenceLayout {
            sentence: sentence.to_owned(),
            rows,
            roman,
            size,
        }
    }

    pub(super) fn paint(
        &mut self,
        ui: &mut Ui,
        origin: Pos2,
        layout: &SentenceLayout,
        area: Rect,
    ) -> Option<Word> {
        self.draw(ui, origin, layout, area, true)
    }

    /// Furigana help during comprehension must not reveal dictionary glosses.
    pub(super) fn paint_prompt(&mut self, ui: &mut Ui, layout: &SentenceLayout, area: Rect) {
        self.draw(ui, area.min, layout, area, false);
    }

    fn draw(
        &mut self,
        ui: &mut Ui,
        origin: Pos2,
        layout: &SentenceLayout,
        area: Rect,
        interactive: bool,
    ) -> Option<Word> {
        let clip = area.intersect(ui.clip_rect());
        let painter = ui.painter().with_clip_rect(clip);
        let id = ui.next_auto_id();
        ui.skip_ahead_auto_ids(1);
        if !clip.is_positive() || !ui.is_rect_visible(clip) {
            return None;
        }
        for row in &layout.rows {
            painter.galley(origin + vec2(0., row.base_y), row.galley.clone(), INK);
            for (x, annotation) in &row.ruby {
                painter.galley(
                    origin + vec2(*x, row.base_y - annotation.size().y - 1.),
                    annotation.clone(),
                    RED,
                );
            }
        }
        if let Some((y, roman)) = &layout.roman {
            painter.galley(origin + vec2(0., *y), roman.clone(), MUTED);
        }
        let sentence = &layout.sentence;
        let sentence_bounds = Rect::from_min_size(origin, layout.size).intersect(clip);
        let Some(words) = self.cache.get(sentence) else {
            let response = ui.interact(sentence_bounds, id, egui::Sense::hover());
            if ui.is_rect_visible(sentence_bounds) && crate::reference::available() {
                if self.prepare(ui.ctx(), sentence) {
                    ui.ctx().request_repaint();
                }
                response.on_hover_text("Looking up words…");
            }
            return None;
        };

        if !interactive {
            return None;
        }
        let mut selected = None;
        for (row_index, line) in layout.rows.iter().enumerate() {
            let Some(row) = line.galley.rows.first() else {
                continue;
            };
            let offset = line.offset;
            let end = offset + row.glyphs.len();
            let top = origin + vec2(0., line.base_y) + row.pos.to_vec2();
            for entry in words {
                let SentenceWord { range, word, .. } = entry;
                let start = range.start.max(offset);
                let stop = range.end.min(end);
                if start >= stop {
                    continue;
                }
                let first = &row.glyphs[start - offset];
                let last = &row.glyphs[stop - offset - 1];
                let base_top = first.pos.y - first.font_ascent;
                let base_bottom = base_top + first.font_height;
                let bounds = Rect::from_min_max(
                    top + vec2(first.pos.x, 0.),
                    top + vec2(last.pos.x + last.advance_width, base_bottom),
                )
                .intersect(clip);
                if !bounds.is_positive() {
                    continue;
                }
                let response = ui
                    .interact(
                        bounds,
                        id.with((range.start, row_index)),
                        egui::Sense::click(),
                    )
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                if response.hovered() {
                    ui.painter().line_segment(
                        [bounds.left_bottom(), bounds.right_bottom()],
                        Stroke::new(1.5, RED),
                    );
                }
                if response.clicked() {
                    selected = Some(word.clone());
                }
                word_preview(&response, sentence_bounds, word);
            }
        }
        selected
    }
}
