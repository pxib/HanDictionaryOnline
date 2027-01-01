use super::*;
use egui::{FontId, Galley};
use std::{
    collections::{HashMap, HashSet, VecDeque},
    ops::Range,
    sync::{Arc, Condvar, Mutex, mpsc},
};

struct SentenceWord {
    range: Range<usize>,
    word: Word,
    reading: String,
    ruby: Vec<(Range<usize>, String)>,
    roman: String,
    options: Option<ReadingOptions>,
}

pub(super) struct ReadingOptions {
    pub alternatives: Vec<(String, Word)>,
    pub support: Option<u8>,
    pub manual: bool,
}

impl ReadingOptions {
    pub fn label(&self) -> String {
        if self.manual {
            "Your reading".into()
        } else if let Some(score) = self.support {
            format!("Model support {score}%")
        } else {
            "Context or dictionary choice".into()
        }
    }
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
            && crate::reference::is_polite_thanks_kanji(surface))
        || (surface.contains(|ch: char| ch.is_ascii_digit())
            && dictionary::normalize(surface) == dictionary::normalize(&word.term))
    {
        Some(word.reading.clone())
    } else {
        crate::reference::counter_reading(surface, word)
            .or_else(|| crate::reference::conjugated_reading(surface, word))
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

struct Analysis {
    words: Words,
    tokens: Vec<crate::morphology::Token>,
}

fn analyze(sentence: &str) -> Analysis {
    let tokens = crate::morphology::analyze(sentence);
    let words = dictionary_links(sentence, &tokens);
    Analysis { words, tokens }
}

#[cfg(test)]
fn lookup(sentence: &str) -> Words {
    analyze(sentence).words
}

fn dictionary_links(sentence: &str, tokens: &[crate::morphology::Token]) -> Words {
    let offsets: Vec<_> = sentence
        .char_indices()
        .map(|(i, _)| i)
        .chain([sentence.len()])
        .collect();
    crate::reference::sentence_words(sentence, tokens)
        .into_iter()
        .map(|(range, mut word)| {
            let start = offsets[range.start];
            let end = offsets[range.end];
            let surface = &sentence[start..end];
            let advice = crate::reference::readings::rank(
                &mut word,
                surface,
                &sentence[..start],
                &sentence[end..],
            );
            let mut link = make_link(range, surface, word);
            if let Some(advice) = advice {
                let mut alternatives = vec![];
                for alt in advice.alternatives {
                    let reading = surface_reading(surface, &sentence_ruby(surface, &alt));
                    if reading != link.reading && !alternatives.iter().any(|(r, _)| r == &reading) {
                        alternatives.push((reading, alt));
                    }
                }
                if !alternatives.is_empty() {
                    link.options = Some(ReadingOptions {
                        alternatives,
                        support: advice.support,
                        manual: false,
                    });
                }
            }
            link
        })
        .collect()
}

fn make_link(range: Range<usize>, surface: &str, word: Word) -> SentenceWord {
    let ruby = sentence_ruby(surface, &word);
    let reading = surface_reading(surface, &ruby);
    let roman = sentence_word_romaji(surface, &word, &reading);
    let ruby = ruby
        .into_iter()
        .map(|(part, kana)| (range.start + part.start..range.start + part.end, kana))
        .collect();
    SentenceWord {
        range,
        word,
        reading,
        ruby,
        roman,
        options: None,
    }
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
    if word.inflection.is_some()
        && word.pos.iter().any(|tag| tag == "adj-na")
        && let Some(ending @ ("な" | "だ")) = surface.strip_prefix(&word.term)
        && let Some(base) = reading.strip_suffix(ending)
    {
        return format!(
            "{} {}",
            crate::reference::segmented_romaji(&word.term, base),
            ending.to_romaji()
        );
    }
    // Kana spellings of に就いて, に因って etc. use the same lexical split.
    if surface == reading
        && surface.starts_with('に')
        && word.term.starts_with('に')
        && word.pos.iter().any(|tag| tag == "exp")
    {
        return crate::reference::segmented_romaji(&word.term, reading);
    }
    if word.pos.iter().any(|pos| pos == "prt")
        && let Some(roman) = surface.chars().next().filter(|_| surface.chars().count() == 1).and_then(crate::reference::particle_romaji)
    {
        return roman.into();
    }
    if word.inflection.is_some()
        && let Some(stem) = surface
            .strip_suffix("ください")
            .or_else(|| surface.strip_suffix("下さい"))
        && stem.ends_with(['て', 'で'])
        && let Some(base) = reading.strip_suffix("ください")
    {
        return format!("{} kudasai", crate::reference::segmented_romaji(stem, base));
    }
    if matches!(word.term.as_str(), "とする" | "にする")
        && let Some(particle @ ('と' | 'に')) = surface.chars().next()
        && let Some(rest) = surface.strip_prefix(particle)
        && let Some(sound) = reading.strip_prefix(particle)
        && !rest.is_empty()
    {
        let roman = if particle == 'と' { "to" } else { "ni" };
        let inner = sentence_word_romaji(rest, word, sound);
        return format!("{roman} {inner}");
    }
    if word.inflection.is_some() {
        for aux in [
            "いませんでした",
            "いなかった",
            "いました",
            "いません",
            "いない",
            "います",
            "いた",
            "いる",
        ] {
            if let Some(stem) = surface.strip_suffix(aux)
                && stem.ends_with(['て', 'で'])
                && let Some(base) = reading.strip_suffix(aux)
                && !base.is_empty()
            {
                let ending = if aux == "いませんでした" {
                    "imasen deshita".into()
                } else {
                    aux.to_romaji()
                };
                return format!(
                    "{} {ending}",
                    sentence_word_romaji(stem, word, base)
                );
            }
        }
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
    if word.inflection.is_some()
        && !word.term.is_empty()
        && word.classes(&word.term) & crate::conjugation::Class::SuruNoun.bit() != 0
        && let Some(tail) = surface.strip_prefix(&word.term)
        && !tail.is_empty()
        && tail != surface
        && let Some(sound_tail) = reading
            .to_hiragana()
            .strip_prefix(&word.reading.to_hiragana())
        && !sound_tail.is_empty()
    {
        return format!(
            "{} {}",
            crate::reference::segmented_romaji(&word.term, &word.reading),
            crate::reference::segmented_romaji(tail, sound_tail)
        );
    }
    crate::reference::segmented_romaji(surface, reading)
}

fn integer_romaji(digits: &str) -> String {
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
    let digit = crate::reference::is_decimal_digit;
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
    use wana_kana::IsJapaneseChar;

    let chars: Vec<_> = sentence.chars().collect();
    // Punctuation and an unlinked name can share a gap. Keep their ranges
    // separate so they get the same spacing as a linked word.
    let gap_parts = |range: Range<usize>, parts: &mut Vec<(String, Range<usize>)>| {
        let mut start = range.start;
        for i in range.clone() {
            if chars[i] == '・'
                && i > 0
                && chars[i - 1].is_katakana()
                && chars.get(i + 1).is_some_and(|c| c.is_katakana())
            {
                if start < i {
                    parts.push((
                        gap_romaji(&chars[start..i].iter().collect::<String>()),
                        start..i,
                    ));
                }
                start = i + 1;
            } else if matches!(chars[i], '、' | '。' | '！' | '？') {
                parts.push((
                    gap_romaji(&chars[start..=i].iter().collect::<String>()),
                    start..i + 1,
                ));
                start = i + 1;
            }
        }
        if start < range.end {
            let gap: String = chars[start..range.end].iter().collect();
            parts.push((gap_romaji(&gap), start..range.end));
        }
    };
    let mut cursor = 0;
    let mut parts = Vec::with_capacity(words.len().saturating_mul(2) + 1);
    for word in words {
        gap_parts(cursor..word.range.start, &mut parts);
        parts.push((word.roman.clone(), word.range.clone()));
        cursor = word.range.end;
    }
    gap_parts(cursor..chars.len(), &mut parts);
    parts
}

fn romaji_needs_space(previous: &str, value: &str) -> bool {
    previous.ends_with(|c: char| {
        !c.is_whitespace() && !matches!(c, '(' | '「' | '『' | '（' | '‘' | '“')
    }) && value.starts_with(|c: char| {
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

impl Analysis {
    fn has_manual(&self) -> bool {
        self.words
            .iter()
            .any(|word| word.options.as_ref().is_some_and(|opts| opts.manual))
    }
}

const CACHE_CAP: usize = 128;
const LOW_QUEUE_CAP: usize = 32;

#[derive(Default)]
struct WorkQueue {
    high: VecDeque<(String, Context)>,
    low: VecDeque<(String, Context)>,
    active: Option<String>,
    closed: bool,
}

struct Worker {
    queue: Arc<(Mutex<WorkQueue>, Condvar)>,
    rx: mpsc::Receiver<(String, Analysis)>,
}

impl Worker {
    fn spawn() -> Self {
        let queue = Arc::new((Mutex::new(WorkQueue::default()), Condvar::new()));
        let (tx, rx) = mpsc::channel();
        let worker_queue = Arc::clone(&queue);
        std::thread::spawn(move || {
            let (lock, cond) = &*worker_queue;
            loop {
                let (sentence, ctx) = {
                    let mut state = match lock.lock() {
                        Ok(guard) => guard,
                        Err(poisoned) => poisoned.into_inner(),
                    };
                    state.active = None;
                    loop {
                        if let Some(job) = state
                            .high
                            .pop_front()
                            .or_else(|| state.low.pop_front())
                        {
                            state.active = Some(job.0.clone());
                            break job;
                        }
                        if state.closed {
                            return;
                        }
                        state = match cond.wait(state) {
                            Ok(guard) => guard,
                            Err(poisoned) => poisoned.into_inner(),
                        };
                    }
                };
                let analysis = analyze(&sentence);
                if tx.send((sentence, analysis)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
        Self { queue, rx }
    }

    fn enqueue(&self, sentence: String, ctx: Context, high: bool) -> Option<String> {
        let (lock, cond) = &*self.queue;
        let mut state = match lock.lock() {
            Ok(guard) => guard,
            Err(poisoned) => poisoned.into_inner(),
        };
        if state.active.as_deref() == Some(sentence.as_str()) {
            return None;
        }
        let mut dropped = None;
        if high {
            state.low.retain(|(s, _)| s != &sentence);
            if !state.high.iter().any(|(s, _)| s == &sentence) {
                state.high.push_back((sentence, ctx));
            }
        } else if !state.high.iter().any(|(s, _)| s == &sentence)
            && !state.low.iter().any(|(s, _)| s == &sentence)
        {
            if state.low.len() >= LOW_QUEUE_CAP {
                dropped = state.low.pop_front().map(|(s, _)| s);
            }
            state.low.push_back((sentence, ctx));
        }
        cond.notify_one();
        dropped
    }
}

impl Drop for Worker {
    fn drop(&mut self) {
        let (lock, cond) = &*self.queue;
        if let Ok(mut state) = lock.lock() {
            state.closed = true;
            cond.notify_one();
        }
    }
}

#[derive(Default)]
pub(super) struct SentenceLinks {
    cache: HashMap<String, Analysis>,
    order: VecDeque<String>,
    in_flight: HashSet<String>,
    overrides: HashMap<String, Vec<crate::sentences::ReadingOverride>>,
    worker: Option<Worker>,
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

fn word_preview(response: &egui::Response, sentence: Rect, entry: &SentenceWord) {
    use egui::{RichText, Tooltip, emath::RectAlign};
    let word = &entry.word;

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
        if let Some(options) = &entry.options {
            let other = options
                .alternatives
                .iter()
                .map(|(s, _)| s.as_str())
                .collect::<Vec<_>>()
                .join(" · ");
            ui.label(
                RichText::new(format!("{}  ·  Also {other}", options.label()))
                    .font(font(14.))
                    .color(MUTED),
            );
        }
        ui.label(
            RichText::new("Click to open word page")
                .font(font(12.))
                .color(MUTED),
        );
    });
}

impl SentenceLinks {
    pub(super) fn sync_overrides(&mut self, pinned: &[crate::sentences::Pinned]) {
        for item in pinned {
            if item.readings.is_empty() {
                continue;
            }
            self.overrides
                .insert(item.example.ja.clone(), item.readings.clone());
            if let Some(analysis) = self.cache.get_mut(&item.example.ja) {
                Self::apply_overrides(&item.example.ja, analysis, &item.readings);
            }
        }
    }

    pub(super) fn overrides_for(
        &self,
        sentence: &str,
    ) -> Vec<crate::sentences::ReadingOverride> {
        self.overrides.get(sentence).cloned().unwrap_or_default()
    }

    pub(super) fn reading_for(&self, sentence: &str, term: &str) -> Option<&str> {
        self.overrides
            .get(sentence)?
            .iter()
            .find(|entry| entry.term == term)
            .map(|entry| entry.reading.as_str())
    }

    fn apply_overrides(
        sentence: &str,
        analysis: &mut Analysis,
        overrides: &[crate::sentences::ReadingOverride],
    ) {
        for entry in overrides {
            let Some(link) = analysis
                .words
                .iter_mut()
                .find(|w| w.range.start == entry.start && w.range.end == entry.end)
            else {
                continue;
            };
            if link.reading == entry.reading && link.word.term == entry.term {
                continue;
            }
            let Some(options) = link.options.as_mut() else {
                continue;
            };
            let Some(choice) = options
                .alternatives
                .iter()
                .position(|(reading, word)| reading == &entry.reading && word.term == entry.term)
            else {
                continue;
            };
            let (_, alt) = options.alternatives[choice].clone();
            let surface: String = sentence
                .chars()
                .skip(link.range.start)
                .take(link.range.len())
                .collect();
            let mut next = make_link(link.range.clone(), &surface, alt);
            if link.word.term != next.word.term
                && let Some(head) = analysis
                    .tokens
                    .iter_mut()
                    .find(|t| t.range.start == link.range.start && t.pos == "VERB")
            {
                head.lemma.clone_from(&next.word.term);
            }
            options.manual = true;
            options.alternatives[choice] = (link.reading.clone(), link.word.clone());
            next.options = link.options.take();
            *link = next;
        }
    }

    pub(super) fn reading_options(&self, sentence: &str, index: usize) -> Option<&ReadingOptions> {
        self.words(sentence)?.get(index)?.options.as_ref()
    }

    pub(super) fn choose_reading(
        &mut self,
        sentence: &str,
        index: usize,
        choice: usize,
    ) -> Vec<crate::sentences::ReadingOverride> {
        let Some(analysis) = self.cache.get_mut(sentence) else {
            return self.overrides_for(sentence);
        };
        let Some(link) = analysis.words.get_mut(index) else {
            return self.overrides_for(sentence);
        };
        let Some(options) = link.options.as_mut() else {
            return self.overrides_for(sentence);
        };
        let Some((_, alt)) = options.alternatives.get(choice) else {
            return self.overrides_for(sentence);
        };
        let surface: String = sentence
            .chars()
            .skip(link.range.start)
            .take(link.range.len())
            .collect();
        let mut next = make_link(link.range.clone(), &surface, alt.clone());
        if link.word.term != next.word.term
            && let Some(head) = analysis
                .tokens
                .iter_mut()
                .find(|t| t.range.start == link.range.start && t.pos == "VERB")
        {
            head.lemma.clone_from(&next.word.term);
        }
        options.manual = true;
        options.alternatives[choice] = (link.reading.clone(), link.word.clone());
        next.options = link.options.take();
        let selected = crate::sentences::ReadingOverride {
            start: next.range.start,
            end: next.range.end,
            term: next.word.term.clone(),
            reading: next.reading.clone(),
        };
        *link = next;
        let list = self.overrides.entry(sentence.to_owned()).or_default();
        list.retain(|entry| entry.start != selected.start || entry.end != selected.end);
        list.push(selected);
        list.clone()
    }

    pub(super) fn tokens(&self, sentence: &str) -> &[crate::morphology::Token] {
        self.cache.get(sentence).map_or(&[], |entry| &entry.tokens)
    }

    fn words(&self, sentence: &str) -> Option<&Words> {
        self.cache.get(sentence).map(|entry| &entry.words)
    }

    pub(super) fn vocabulary(
        &self,
        sentence: &str,
    ) -> impl Iterator<Item = (Range<usize>, &Word, &str)> {
        self.words(sentence)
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
        let Some(words) = self.words(sentence) else {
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

    fn touch(&mut self, sentence: &str) {
        if let Some(pos) = self.order.iter().position(|s| s == sentence) {
            self.order.remove(pos);
        }
        self.order.push_back(sentence.to_owned());
    }

    fn insert_cache(&mut self, sentence: String, mut analysis: Analysis) {
        if let Some(saved) = self.overrides.get(&sentence) {
            Self::apply_overrides(&sentence, &mut analysis, saved);
        }
        self.touch(&sentence);
        self.cache.insert(sentence, analysis);
        while self.cache.len() > CACHE_CAP {
            let evict_pos = self
                .order
                .iter()
                .position(|key| self.cache.get(key).is_some_and(|a| !a.has_manual()))
                .unwrap_or(0);
            let Some(evicted) = self.order.remove(evict_pos) else {
                break;
            };
            self.cache.remove(&evicted);
        }
    }

    fn poll(&mut self) {
        let Some(worker) = &self.worker else {
            return;
        };
        let mut finished = Vec::new();
        while let Ok(item) = worker.rx.try_recv() {
            finished.push(item);
        }
        for (sentence, analysis) in finished {
            self.in_flight.remove(&sentence);
            self.insert_cache(sentence, analysis);
        }
    }

    /// Convert a sentence with the same contextual readings used by its
    /// rendered romaji line.
    pub(super) fn romaji(&mut self, sentence: &str) -> String {
        self.poll();
        if let Some(words) = self.words(sentence) {
            let romaji = sentence_romaji(sentence, words);
            self.touch(sentence);
            return romaji;
        }

        let analysis = analyze(sentence);
        self.insert_cache(sentence.to_owned(), analysis);
        sentence_romaji(sentence, self.words(sentence).map_or(&[], Vec::as_slice))
    }

    fn enqueue(&mut self, ctx: &Context, sentence: &str, high: bool) -> bool {
        self.poll();
        if self.cache.contains_key(sentence) {
            self.touch(sentence);
            return true;
        }
        if !high && self.in_flight.contains(sentence) {
            return false;
        }
        let worker = self.worker.get_or_insert_with(Worker::spawn);
        if let Some(dropped) = worker.enqueue(sentence.to_owned(), ctx.clone(), high) {
            self.in_flight.remove(&dropped);
        }
        self.in_flight.insert(sentence.to_owned());
        false
    }

    /// Queue the main searched sentence ahead of surrounding example items.
    pub(super) fn prepare_priority(&mut self, ctx: &Context, sentence: &str) -> bool {
        self.enqueue(ctx, sentence, true)
    }

    /// Start the same lookup used by the renderer without displaying the
    /// Japanese transcript during a listening question.
    pub(super) fn prepare(&mut self, ctx: &Context, sentence: &str) -> bool {
        self.enqueue(ctx, sentence, false)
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
        let words = self
            .words(sentence)
            .filter(|_| crate::reference::available());
        let highlights = focus.map_or_else(Vec::new, |word| focus_ranges(sentence, words, word));
        let annotations = words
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
        let Some(words) = self.words(sentence) else {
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
                word_preview(&response, sentence_bounds, entry);
            }
        }
        selected
    }
}


#[cfg(test)]
mod tests;