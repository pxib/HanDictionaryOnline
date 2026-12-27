//! Printed Japanese OCR. Layout uses projections of the foreground mask.
//! The classifier sees the original antialiased ink, always upright.
use crate::classifier::Classifier;
use image::{GrayImage, imageops};
use std::{ops::Range, sync::LazyLock};

static PRINT: LazyLock<Classifier> = LazyLock::new(|| {
    #[repr(align(4))]
    struct Aligned<const N: usize>([u8; N]);
    const DATA: &[u8] = include_bytes!("../assets/ocr-model.bin");
    static BYTES: Aligned<{ DATA.len() }> = Aligned(*include_bytes!("../assets/ocr-model.bin"));
    assert!(BYTES.0.starts_with(b"OCR1"));
    Classifier::load(&BYTES.0[4..], false)
});

#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
pub enum Direction {
    #[default]
    Auto,
    Horizontal,
    Vertical,
}

#[derive(Default, PartialEq, Eq, Clone, Copy, Debug)]
pub enum LineBreaks {
    #[default]
    Smart,
    Preserve,
    Remove,
}

struct Line {
    band: Span,
    along: Span,
    end: usize,
}

#[derive(Default, Debug, PartialEq, Eq)]
pub struct Reading {
    glyphs: Vec<char>,
    // Character offsets in reading order, with a flag for likely paragraph boundaries.
    breaks: Vec<(usize, bool)>,
}

impl Reading {
    fn new(glyphs: Vec<char>, lines: &[Line]) -> Self {
        let left = lines.iter().map(|l| l.along.start).min().unwrap_or(0);
        let right = lines.iter().map(|l| l.along.end).max().unwrap_or(0);
        // The same measurements work for top-to-bottom text. The next
        // column is to the left, so measure the whitespace in either order.
        let gap = |a: &Line, b: &Line| {
            a.band
                .start
                .max(b.band.start)
                .saturating_sub(a.band.end.min(b.band.end))
        };
        let smallest = lines
            .windows(2)
            .map(|p| gap(&p[0], &p[1]))
            .min()
            .unwrap_or(0);
        let mut breaks = Vec::new();
        for pair in lines.windows(2) {
            let [a, b] = pair else { unreachable!() };
            let em = a.band.len().max(b.band.len());
            let space = gap(a, b);
            let separated = space * 10 >= em * 12 || space > smallest + em * 3 / 5;
            let indented =
                (b.along.start - left) * 4 >= em * 3 && b.along.start > a.along.start + em / 2;
            let remaining = right - a.along.end;
            let finished = matches!(
                glyphs[a.end - 1],
                '。' | '！' | '？' | '」' | '』' | '!' | '?'
            );
            let short = remaining >= em * 2
                || (finished && (remaining * 3 >= em * 2 || a.along.len() < em * 12));
            breaks.push((a.end, separated || indented || short));
        }
        Self { glyphs, breaks }
    }

    pub fn format(&self, mode: LineBreaks) -> String {
        let mut text = String::new();
        let mut boundaries = self.breaks.iter().copied().peekable();
        for (i, ch) in self.glyphs.iter().enumerate() {
            if let Some((_, paragraph)) = boundaries.next_if(|&(at, _)| at == i)
                && (mode == LineBreaks::Preserve || (mode == LineBreaks::Smart && paragraph))
            {
                text.push('\n');
            }
            text.push(*ch);
        }
        text
    }

    // Keep edits to the recognized characters when the user switches
    // modes. A replacement spanning a boundary removes that boundary.
    pub fn edit(&mut self, draft: &str) {
        let next: Vec<_> = draft.chars().filter(|ch| *ch != '\n').collect();
        let prefix = self
            .glyphs
            .iter()
            .zip(&next)
            .take_while(|(a, b)| a == b)
            .count();
        let suffix = self.glyphs[prefix..]
            .iter()
            .rev()
            .zip(next[prefix..].iter().rev())
            .take_while(|(a, b)| a == b)
            .count();
        let old_end = self.glyphs.len() - suffix;
        self.breaks.retain_mut(|(at, _)| {
            if *at > prefix {
                if *at < old_end {
                    return false;
                }
                *at = *at - old_end + next.len() - suffix;
            }
            *at > 0 && *at < next.len()
        });
        self.breaks.dedup_by_key(|b| b.0);
        self.glyphs = next;
    }
}

pub const MAX_PIXELS: usize = 16_777_216;
const EMPTY: &str = "No clear text found. Try a closer crop with stronger contrast.";
const LARGE: &str = "Too much text. Select a smaller area.";

// Otsu's threshold separates paper and ink. Use the larger population
// as paper, mapping both light and dark themes to light ink on black.
fn foreground(gray: &GrayImage) -> Result<GrayImage, &'static str> {
    let mut hist = [0u64; 256];
    for &v in gray.as_raw() {
        hist[v as usize] += 1;
    }
    let total = gray.len() as u64;
    let sum: u64 = hist.iter().enumerate().map(|(i, n)| i as u64 * n).sum();
    let (mut n, mut s) = (0, 0);
    let mut best = 0.;
    let mut levels = None;
    for (i, count) in hist.iter().enumerate() {
        n += count;
        s += i as u64 * count;
        if n == 0 || n == total {
            continue;
        }
        let low = s as f64 / n as f64;
        let high = (sum - s) as f64 / (total - n) as f64;
        let score = (high - low).powi(2) * n as f64 * (total - n) as f64;
        if score > best {
            best = score;
            levels = Some(if n * 2 > total {
                (low, high)
            } else {
                (high, low)
            });
        }
    }
    let (paper, ink) = levels.ok_or(EMPTY)?;
    if (paper - ink).abs() < 24. {
        return Err(EMPTY);
    }
    let mut mask = gray.clone();
    let lut: [u8; 256] = std::array::from_fn(|i| ((i as f64 - paper) * 225. / (ink - paper)) as u8);
    for v in mask.as_mut() {
        *v = lut[*v as usize];
    }
    Ok(mask)
}

// Keep pale antialiasing pixels for the network, but exclude them from
// projections so adjacent characters have a chance to separate.
const EDGE: u8 = 120;
type Span = Range<usize>;

fn runs(profile: &[usize]) -> Vec<Span> {
    let mut spans = Vec::new();
    let mut i = 0;
    while i < profile.len() {
        if profile[i] == 0 {
            i += 1;
            continue;
        }
        let start = i;
        while i < profile.len() && profile[i] > 0 {
            i += 1
        }
        spans.push(start..i);
    }
    spans
}

// Merge small breaks inside a row (e.g. between horizontal strokes).
fn bands(profile: &[usize]) -> Vec<Span> {
    let mut lines: Vec<Span> = Vec::new();
    for span in runs(profile) {
        if let Some(last) = lines.last_mut() {
            // A descender followed by a superscript narrows the gap
            // between two complete lines. Allow a larger relative gap
            // only for a detached stroke.
            let gap = span.start - last.end;
            let ratio = if span.len().min(last.len()) <= gap {
                7
            } else {
                10
            };
            if gap * ratio <= span.end - last.start {
                last.end = span.end;
                continue;
            }
        }
        lines.push(span);
    }
    lines
}

fn spacing(lines: &[Span]) -> f32 {
    let gap = lines
        .windows(2)
        .map(|p| p[1].start - p[0].end)
        .max()
        .unwrap_or(0);
    let width = lines.iter().map(Span::len).max().unwrap_or(1);
    gap as f32 / width as f32
}

// A tall paragraph can have no blank columns, just as a wide block of
// vertical print can have no blank rows. Use the gaps between lines when
// each band spans several character widths. For a single line, the gaps
// are between glyphs and the overall aspect ratio is more reliable.
fn vertical_layout(rows: &[Span], cols: &[Span], width: usize, height: usize) -> bool {
    let multiline = |bands: &[Span], length: usize| {
        bands.len() > 1 && bands.iter().all(|r| r.len() * 2 <= length) && spacing(bands) >= 0.3
    };
    if cols.len() == 1 && multiline(rows, width) {
        false
    } else if rows.len() == 1 && multiline(cols, height) {
        true
    } else if rows.len() == 1 || cols.len() == 1 {
        height > width
    } else {
        spacing(cols) > spacing(rows)
    }
}

// Score the possible groupings of disconnected radicals with the classifier.
// A narrow slice is plausible for a digit or bracket but rarely a whole kanji.
#[derive(Clone)]
struct Cell {
    along: Span,
    across: Span,
    ch: char,
}

// The print model has no ASCII square brackets. Look for a matched pair
// above the baseline, including faint antialiasing along the spines.
fn reference_layout(
    profile: &[usize],
    line: &Span,
    mask: &GrayImage,
    tight: impl Fn(&Span) -> Span,
) -> (Span, Vec<Cell>) {
    let mut brackets = Vec::new();
    let mut opening: Option<Cell> = None;
    let em = line.len();
    for along in runs(profile) {
        if along.len() < 2 || along.len() * 3 > em {
            continue;
        }
        let across = tight(&along);
        if across.len() < 7
            || across.len() * 2 < em
            || along.len() * 2 > across.len()
            || (line.end - across.end) * 8 < em
        {
            continue;
        }
        let ink = |x: usize, y: usize| mask.as_raw()[y * mask.width() as usize + x] >= EDGE / 2;
        let left = along.start;
        let right = along.end - 1;
        let top = across.start;
        let bottom = across.end - 1;
        let spine = |x| across.clone().all(|y| ink(x, y));
        let arm = |x| {
            ink(x, top)
                && ink(x, bottom)
                && (top + across.len() / 4..across.end - across.len() / 4).all(|y| !ink(x, y))
        };
        if spine(left) && arm(right) {
            opening = Some(Cell {
                along,
                across,
                ch: '[',
            });
        } else if spine(right) && arm(left)
            && let Some(start) = opening.take()
            && top.abs_diff(start.across.start) <= 1
            && across.end.abs_diff(start.across.end) <= 1
            && left - start.along.end <= em * 6
            && profile[start.along.end..left].iter().any(|&p| p > 0)
            // Full-size 【】 can also have flat edges, but normally
            // enclose glyphs extending down to the baseline.
            && tight(&(start.along.end..left)).end < across.end
        {
            brackets.push(start);
            brackets.push(Cell {
                along,
                across,
                ch: ']',
            });
        }
    }
    if brackets.is_empty() {
        return (line.clone(), brackets);
    }
    // Superscripts raise the top of the row. Measure the surrounding
    // text separately so its full-size kana aren't mistaken for small kana.
    let mut main = line.clone();
    let mut body = profile.to_vec();
    for [open, close] in brackets.as_chunks::<2>().0 {
        body[open.along.start..close.along.end].fill(0);
    }
    if let Some(top) = runs(&body).iter().map(|span| tight(span).start).min()
        && (line.end - top) * 3 >= em * 2
    {
        main.start = top;
    }
    (main, brackets)
}

fn shape_cost(ch: char, width: f32, height: f32) -> f32 {
    let (w, h) = match ch {
        '…' => (0.9, 0.12),
        '＝' => (0.7, 0.3),
        '-' => (0.36, 0.09),
        '/' => (0.43, 0.92),
        '・' => (0.2, 0.2),
        '。' | '、' => (0.27, 0.27),
        'ー' | '一' => (0.9, 0.13),
        '「' | '」' | '『' | '』' => (0.37, 0.74),
        '（' | '）' | '【' | '】' => (0.33, 1.0),
        '“' | '”' => (0.35, 0.32),
        '！' | '：' | '1' | 'I' | 'l' | 'i' => (0.22, 0.78),
        '卜' | 'ト' => (0.55, 0.85),
        '亅' | 'J' => (0.35, 0.78),
        '0'..='9' => (0.51, 0.78),
        'a'..='z' => (0.49, 0.66),
        'A'..='Z' => (0.61, 0.78),
        'ぁ'..='ヿ' => (0.81, 0.81),
        _ => (0.96, 0.96),
    };
    ((width - w).powi(2) + (height - h).powi(2)).min(0.55)
}

fn split_runs(
    profile: &[usize],
    line: &Span,
    vertical: bool,
    mask: &GrayImage,
) -> Result<Vec<Span>, &'static str> {
    let em = line.len();
    // A projection can be solid even where two glyphs don't touch. Score
    // the actual ink crossing each possible cut, including antialiasing.
    let stride = mask.width() as usize;
    let bridge = |cut: usize| {
        line.clone()
            .map(|b| {
                let (i, step) = if vertical {
                    (cut * stride + b, stride)
                } else {
                    (b * stride + cut, 1)
                };
                let ink = mask.as_raw();
                ink[i].min(ink[i - step]).saturating_sub(EDGE / 2) as usize
            })
            .sum::<usize>()
    };
    let mut coarse = Vec::new();
    for mut run in runs(profile) {
        // Break up long runs first. A run can start or end inside a kanji.
        while run.len() * 10 > em * 13 {
            let count = ((run.len() as f32 / (em as f32 * 1.08)).round() as usize).max(2);
            let mid = run.start + run.len() / count;
            let r = if run.len() * 10 < em * 18 {
                em * 2 / 5
            } else {
                em / 5
            };
            let cut = (mid - r..=mid + r)
                .min_by_key(|&i| (profile[i - 1] + profile[i]) * 5 + i.abs_diff(mid))
                .unwrap();
            coarse.push(run.start..cut);
            run.start = cut;
        }
        coarse.push(run);
    }
    let mut parts = Vec::new();
    for (i, run) in coarse.iter().enumerate() {
        // Offer an alternative boundary for touching letters or radicals.
        // Try wide runs, neighbours of fragments, and possible punctuation
        // before a large space. The path search can still join both halves.
        let wide = run.len() * 10 > em * 11;
        let fragment = |r: &Span| r.len() * 3 < em * 2;
        let adjacent =
            (i > 0 && fragment(&coarse[i - 1])) || coarse.get(i + 1).is_some_and(fragment);
        let space = coarse
            .get(i + 1)
            .is_none_or(|r| (r.start - run.end) * 2 >= em);
        let inset = (em / 5).max(1);
        // A pair of touching lowercase letters may fit in less than one em.
        let short_pair = !vertical
            && adjacent
            && run.len() * 3 >= em * 2
            && line
                .clone()
                .filter(|&y| run.clone().any(|x| mask.as_raw()[y * stride + x] >= EDGE))
                .count()
                * 3
                <= em * 2;
        if run.len() > 2 * inset
            && (wide
                || short_pair
                || (adjacent && run.len() * 10 >= em * 9)
                || (!vertical && space && run.len() * 2 > em))
        {
            let mid = run.start + run.len() / 2;
            let (cut, ink) = (run.start + inset..=run.end - inset)
                .map(|j| (j, bridge(j)))
                .min_by_key(|&(j, ink)| ink + j.abs_diff(mid) * 3)
                .unwrap();
            if wide || ink == 0 || ((space || run.len() * 10 >= em * 9) && ink < usize::from(EDGE))
            {
                parts.push(run.start..cut);
                parts.push(cut..run.end);
                continue;
            }
        }
        parts.push(run.clone());
    }
    if parts.len() > 2000 {
        return Err(LARGE);
    }
    Ok(parts)
}

fn cells(
    profile: &[usize],
    line: &Span,
    vertical: bool,
    mask: &GrayImage,
    tight: impl Fn(&Span) -> Span,
    brackets: &[Cell],
) -> Result<Vec<Cell>, &'static str> {
    let parts = split_runs(profile, line, vertical, mask)?;
    let mut path = vec![(0., 0, None::<Cell>); parts.len() + 1];
    let mut candidates = 0;
    let mut markers = brackets.iter().peekable();
    let mut reference = None;
    let mut first = 0;
    for end in 1..=parts.len() {
        // Never merge a reference or its brackets with the body text.
        if let Some(marker) = markers.next_if(|m| m.along == parts[end - 1]) {
            path[end] = (path[end - 1].0, end - 1, Some(marker.clone()));
            reference = (marker.ch == '[').then_some(&marker.across);
            first = end;
            continue;
        }
        let band = reference.unwrap_or(line);
        let em = band.len();
        let mut best = (f32::INFINITY, 0, None);
        let mut gap = 0;
        for start in (first..end).rev() {
            let width = parts[end - 1].end - parts[start].start;
            if start + 1 != end && (width * 10 > em * 13 || gap * 2 > em || end - start > 6) {
                break;
            }
            let along = parts[start].start..parts[end - 1].end;
            let mut across = tight(&along);
            if reference.is_some() {
                // A thin stroke on a small, colored number may fall below
                // the projection threshold. Keep it in the classifier crop.
                let faint = |row: usize| {
                    along
                        .clone()
                        .any(|x| mask.as_raw()[row * mask.width() as usize + x] >= EDGE / 2)
                };
                while across.start > band.start && faint(across.start - 1) {
                    across.start -= 1;
                }
                while across.end < band.end && faint(across.end) {
                    across.end += 1;
                }
            }
            let (x, y) = if vertical {
                (&across, &along)
            } else {
                (&along, &across)
            };
            candidates += 1;
            if candidates > 2500 {
                return Err(LARGE);
            }
            let (mut ch, margin) = classify(mask, x.clone(), y.clone());
            let prev = path[start].2.as_ref();
            if !vertical {
                let after_letter = prev
                    .is_some_and(|p| p.ch.is_ascii_alphabetic() && x.start - p.along.end <= em / 4);
                ch = match ch {
                    '丿' | '／'
                        if after_letter
                            && y.len() * 5 >= em * 4
                            && x.len() * 2 <= em
                            && end < parts.len()
                            && parts[end].start - x.end <= em / 4 =>
                    {
                        '/'
                    }
                    '「' if after_letter && y.len() * 3 <= em * 2 && x.len() * 3 <= em => 'r',
                    '一' | 'ー'
                        if x.len() * 2 <= em
                            && y.len() * 5 <= em
                            && y.start >= band.start + em / 3
                            && y.end <= band.end - em / 4 =>
                    {
                        '-'
                    }
                    _ => ch,
                };
            }
            // Aligned Latin letters can otherwise merge into a plausible kanji.
            // Require separate ink or strong evidence for a touching pair.
            let separated = start == 0 || parts[start - 1].end < along.start;
            let latin = (separated || margin >= 3.)
                && !vertical
                && (end == start + 1 || (margin >= 6. && gap == 0))
                && ch.is_ascii_alphabetic()
                && y.len() * 8 <= em * 7
                && prev.is_some_and(|p| {
                    (p.ch.is_ascii_alphabetic() || p.ch == '亅')
                        && x.start - p.along.end <= em / 4
                        && (p.across.end.abs_diff(y.end) <= em / 8
                            || p.across.start.abs_diff(y.start) <= em / 8)
                });
            // An opening bracket leaves space on the left of its square,
            // and a closing bracket on the right.
            let bracket = !vertical
                && width * 2 <= em
                && y.len() * 3 >= em * 2
                && ((matches!(ch, '」' | '』' | '）' | '】')
                    && (end == parts.len() || (parts[end].start - along.end) * 2 >= em))
                    || (matches!(ch, '「' | '『' | '（' | '【')
                        && (start == 0 || (along.start - parts[start - 1].end) * 2 >= em)));
            // Consecutive half-width digits often fit one kanji square.
            // Reward them only when their top and bottom edges align.
            let number = !vertical
                && (separated || margin >= 2.)
                && prev.is_some_and(|prev| {
                    prev.ch.is_ascii_digit()
                        && prev.across.start.abs_diff(y.start) <= em / 8
                        && prev.across.end.abs_diff(y.end) <= em / 8
                        && x.len() * 3 <= em * 2
                        && x.start - prev.along.end <= em / 3
                });
            if number && matches!(ch, 'o' | 'O') {
                ch = '0'
            }
            let low_dot = !vertical
                && y.start.saturating_sub(band.start) * 5 >= em * 3
                && x.len().max(y.len()) * 5 <= em * 2
                && (end == parts.len() || (parts[end].start - along.end) * 3 >= em);
            let decimal = !vertical
                && ch == '・'
                && y.start >= band.start + em * 2 / 3
                && prev.is_some_and(|p| p.ch.is_ascii_digit())
                && end < parts.len()
                && (parts[end].start - along.end) * 3 < em;
            let cost = if low_dot {
                // A full stop or comma sits low in its own square, often
                // closer to the previous glyph than its detached radicals.
                ch = match ch {
                    '〇' | 'O' | 'o' | '0' | '。' => '。',
                    _ => '、',
                };
                path[start].0 + 0.01
            } else if !vertical
                && matches!(ch, '、' | '。')
                && y.end.saturating_sub(band.start) * 4 < em * 3
            {
                // A short stroke halfway up the row can be part of ッ.
                path[start].0 + 0.5
            } else if bracket || decimal {
                path[start].0 - 0.08
            } else if latin {
                path[start].0 + if margin >= 2. { -0.06 } else { 0.035 }
            } else if number && ch.is_ascii_digit() {
                // Identical baselines and cap heights also support the
                // previous digit, which may have been ambiguous on its own.
                let aligned = prev.is_some_and(|prev| prev.across == *y);
                path[start].0 + if aligned { -0.08 } else { 0.015 }
            } else {
                let geometry =
                    shape_cost(ch, x.len() as f32 / em as f32, y.len() as f32 / em as f32);
                path[start].0
                    + 0.055
                    + geometry
                    + (0.22 - 0.025 * margin).max(0.)
                    + 1.3 * (gap as f32 / em as f32).powi(2)
            };
            if cost < best.0 {
                best = (cost, start, Some(Cell { along, across, ch }))
            }
            if low_dot && separated {
                break;
            }
            if start > 0 {
                gap = gap.max(parts[start].start - parts[start - 1].end)
            }
        }
        path[end] = best;
    }
    let mut result = Vec::new();
    let mut end = parts.len();
    while end > 0 {
        let start = path[end].1;
        result.push(path[end].2.take().unwrap());
        end = start;
    }
    result.reverse();
    if !vertical {
        latin_case(&mut result);
    }
    Ok(result)
}

// Resizing erases the difference between e.g. S and s. Recover it only
// where a word has clear evidence for both cap height and x-height.
fn latin_case(cells: &mut [Cell]) {
    for word in cells.chunk_by_mut(|a, b| {
        a.ch.is_ascii_alphabetic()
            && b.ch.is_ascii_alphabetic()
            && (b.along.start - a.along.end) * 3 <= a.across.len().max(b.across.len())
    }) {
        if word.len() < 2 {
            continue;
        }
        let height = |c: &Cell| c.across.len();
        if word.iter().any(|c| c.ch.is_ascii_uppercase())
            && word.iter().all(|c| {
                (c.ch.is_ascii_uppercase() || c.ch == 'l')
                    && height(c).abs_diff(height(&word[0])) <= 1
            })
        {
            for c in word {
                if c.ch == 'l' {
                    c.ch = 'I';
                }
            }
            continue;
        }
        let Some(short) = word
            .iter()
            .filter(|c| "aemnruvw".contains(c.ch))
            .map(height)
            .min()
        else {
            continue;
        };
        let tall = word.iter().map(height).max().unwrap();
        if short * 6 > tall * 5 || short * 2 < tall {
            continue;
        }
        for c in word {
            if "COSVXZ".contains(c.ch.to_ascii_uppercase()) {
                if height(c) <= short + short / 10 {
                    c.ch = c.ch.to_ascii_lowercase();
                } else if height(c) >= tall - tall / 10 {
                    c.ch = c.ch.to_ascii_uppercase();
                }
            }
        }
    }
}

fn classify(mask: &GrayImage, x: Span, y: Span) -> (char, f32) {
    let crop = imageops::crop_imm(
        mask,
        x.start as u32,
        y.start as u32,
        x.len() as u32,
        y.len() as u32,
    );
    let side = x.len().max(y.len());
    let dim = |d: usize| ((d * 21 + side / 2) / side).max(1) as u32;
    let (w, h) = (dim(x.len()), dim(y.len()));
    let glyph = imageops::resize(&*crop, w, h, imageops::FilterType::Triangle);
    let mut raster = [0.; 576];
    for (i, j, p) in glyph.enumerate_pixels() {
        raster[((j + (25 - h) / 2) * 24 + i + (25 - w) / 2) as usize] = f32::from(p[0]) / 255.;
    }
    let (logits, _) = PRINT.infer(&raster);
    let (mut first, mut second) = (f32::NEG_INFINITY, f32::NEG_INFINITY);
    let mut winner = ' ';
    for ((&ch, score), &bonus) in PRINT.labels.iter().zip(logits).zip(PRIOR.iter()) {
        let score = score + bonus;
        if score > first {
            second = first;
            first = score;
            winner = ch;
        } else if score > second {
            second = score
        }
    }
    // At small sizes the serifs of a 3 can look like closed loops on
    // the resized raster. An 8 needs a left stroke in both lobes.
    if winner == '8' && x.len() >= 5 && y.len() >= 10 {
        let open = |rows: Span| {
            rows.into_iter().any(|row| {
                (x.start..x.start + x.len() / 2)
                    .all(|col| mask.as_raw()[row * mask.width() as usize + col] < EDGE / 2)
            })
        };
        let inset = y.len() / 5;
        let mid = y.start + y.len() / 2;
        if open(y.start + inset..mid - 1) && open(mid + 1..y.end - inset) {
            winner = '3';
        }
    }
    // Thin Mincho strokes make 日 and 目 almost identical after resizing.
    // Check the original horizontal strokes, away from the two side bars.
    if matches!(winner, '日' | '目') && x.len() >= 6 && y.len() >= 10 {
        let mut bars = 0;
        let mut last = false;
        let inner = x.start + x.len() / 4..x.end - x.len() / 4;
        for row in y {
            let filled = inner
                .clone()
                .filter(|&col| mask.as_raw()[row * mask.width() as usize + col] >= EDGE)
                .count();
            let active = filled * 2 >= inner.len();
            if active && !last {
                bars += 1;
            }
            last = active;
        }
        winner = match bars {
            3 => '日',
            4 => '目',
            _ => winner,
        };
    }
    (winner, first - second)
}

// A limited tie-breaker for visually similar kanji. Count occurrences
// in Kotoba's offline word list, capping the influence of common characters.
static PRIOR: LazyLock<Vec<f32>> = LazyLock::new(|| {
    let mut counts = vec![0u32; PRINT.labels.len()];
    for row in include_str!("../assets/ja_50k.txt").lines() {
        if let Some((word, _)) = row.rsplit_once(' ') {
            for ch in word.chars().filter(|ch| matches!(ch, '一'..='龯')) {
                if let Ok(i) = PRINT.labels.binary_search(&ch) {
                    counts[i] += 1;
                }
            }
        }
    }
    counts
        .into_iter()
        .map(|n| 0.6 * (1. + n as f32).ln().min(4.))
        .collect()
});

fn resolve_script(text: &mut [char]) {
    let kata = |ch: char| matches!(ch, 'ァ'..='ヺ' | 'ー');
    let digit = |ch: char| ch.is_ascii_digit();
    let kanji = |ch: char| matches!(ch, '一'..='龯');
    let mut quoted = false;
    for i in 0..text.len() {
        let left = i.checked_sub(1).map(|j| text[j]).unwrap_or(' ');
        let right = text.get(i + 1).copied().unwrap_or(' ');
        // The long vowel mark in カード can itself look like 一.
        let long_vowel = right == '一' && text.get(i + 2).is_some_and(|&next| kata(next));
        let in_kana = kata(left) || kata(right);
        text[i] = match text[i] {
            '亅' if quoted => '」',
            '亅' | '丿' if right.is_ascii_uppercase() || right.is_ascii_digit() => 'J',
            '卜' if in_kana => 'ト',
            '口' | '囗' if (in_kana || long_vowel) && !kanji(left) => 'ロ',
            '囗' if text.len() > 1 => '口',
            '厶' if in_kana => 'ム',
            '二' if in_kana && left != '第' => 'ニ',
            '力' if (in_kana || long_vowel) && !kanji(left) => 'カ',
            'ー' if !kata(left) && (kanji(left) || kanji(right)) => '一',
            '一' if kata(left)
                && (!kanji(right)
                    || matches!(right, '二' | '力' | '卜')
                    || (i >= 2 && kata(text[i - 2]))) =>
            {
                'ー'
            }
            'o' | 'O' if digit(left) || digit(right) => '0',
            '・' if digit(left) && digit(right) => '.',
            'へ' | 'ヘ' => {
                if in_kana {
                    'ヘ'
                } else {
                    'へ'
                }
            }
            'べ' | 'ベ' => {
                if in_kana {
                    'ベ'
                } else {
                    'べ'
                }
            }
            'ぺ' | 'ペ' => {
                if in_kana {
                    'ペ'
                } else {
                    'ぺ'
                }
            }
            ch => ch,
        };
        match text[i] {
            '「' => quoted = true,
            '」' => quoted = false,
            _ => {}
        }
    }
}

// Width alone is unreliable for narrow faces. In horizontal print, small
// kana sit low in the square. For borderline sizes, use the preceding sound.
fn kana_size(cell: &Cell, previous: Option<char>, line: &Span, vertical: bool) -> char {
    let ch = cell.ch;
    let em = line.len();
    let height = cell.across.len();
    let side = cell.along.len().max(height);
    let offset = cell.across.start.saturating_sub(line.start);
    let prev = previous.unwrap_or(' ');
    let kata = matches!(prev, 'ァ'..='ヺ' | '二');
    let compact = side * 5 <= em * 4;
    let lowered = offset * 10 >= em * 3;
    if ch == 'ケ'
        && !vertical
        && height * 5 <= em * 4
        && offset * 6 >= em
        && matches!(prev, '一'..='龯' | '0'..='9')
    {
        return 'ヶ';
    }
    let small = if vertical {
        compact
    } else if lowered && height * 3 <= em * 2 {
        true
    } else {
        match ch {
            'や' | 'ゆ' | 'よ' | 'ヤ' | 'ユ' | 'ヨ' => {
                (compact && lowered)
                    || (height * 6 <= em * 5
                        && offset * 8 >= em
                        && "きぎしじちぢにひびぴみりキギシジチヂニヒビピミリ二".contains(prev))
            }
            'あ' | 'い' | 'う' | 'え' | 'お' | 'わ' | 'ワ' => compact && lowered,
            'ア' | 'イ' | 'ウ' | 'エ' | 'オ' => {
                compact && (lowered || (kata && offset * 5 >= em))
            }
            'ツ' => {
                (compact && lowered)
                    || (kata && prev != 'ッ' && side * 6 <= em * 5 && offset * 6 >= em)
            }
            'つ' => compact || (side * 6 <= em * 5 && offset * 4 >= em && !prev.is_ascii_digit()),
            _ => false,
        }
    };
    if small {
        for (full, reduced) in "あいうえおつやゆよわアイウエオツヤユヨワ"
            .chars()
            .zip("ぁぃぅぇぉっゃゅょゎァィゥェォッャュョヮ".chars())
        {
            if ch == full {
                return reduced;
            }
        }
    }
    ch
}

pub fn recognize(
    gray: &GrayImage,
    direction: Direction,
    limit: usize,
) -> Result<Reading, &'static str> {
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    if w < 3 || h < 3 {
        return Err(EMPTY);
    }
    if gray.len() > MAX_PIXELS || w.max(h) > 32768 {
        return Err(LARGE);
    }
    let mask = foreground(gray)?;
    let (mut rows, mut cols) = (vec![0; h], vec![0; w]);
    for (y, row) in mask.as_raw().chunks_exact(w).enumerate() {
        for (x, &v) in row.iter().enumerate() {
            if v >= EDGE {
                rows[y] += 1;
                cols[x] += 1
            }
        }
    }
    let continuous_width = runs(&cols).len() == 1;
    let continuous_height = runs(&rows).len() == 1;
    let rows = bands(&rows);
    let cols = bands(&cols);
    let extent = |bands: &[Span]| -> Result<Span, &'static str> {
        Ok(bands.first().ok_or(EMPTY)?.start..bands.last().unwrap().end)
    };
    let x = extent(&cols)?;
    let y = extent(&rows)?;
    let side = x.len().max(y.len());
    if side < 5 {
        return Err(EMPTY);
    }
    // A single character can have completely disjoint strokes (二, 三, 川).
    // Don't interpret those strokes as individual lines.
    if limit == 0 {
        return Err(LARGE);
    }
    if continuous_width
        && rows.len() <= 3
        && rows.iter().all(|band| band.len() * 4 < x.len())
        && (rows.len() == 1 || rows.iter().all(|band| band.len() * 4 <= y.len()))
        && y.len() < x.len()
    {
        let ch = match classify(&mask, x, y).0 {
            'ー' => '一',
            'ニ' => '二',
            other => other,
        };
        return Ok(Reading::new(vec![ch], &[]));
    }
    if (continuous_width || continuous_height)
        && rows.len().max(cols.len()) <= 3
        && x.len().min(y.len()) * 10 >= side * 7
    {
        return Ok(Reading::new(vec![classify(&mask, x, y).0], &[]));
    }
    let vertical = match direction {
        Direction::Auto => vertical_layout(&rows, &cols, x.len(), y.len()),
        Direction::Vertical => true,
        Direction::Horizontal => false,
    };
    let mut lines = if vertical { cols } else { rows };
    if vertical {
        lines.reverse()
    }
    let mut text = Vec::new();
    let mut layout = Vec::new();
    let point = |along, across| {
        if vertical {
            (across, along)
        } else {
            (along, across)
        }
    };
    let occupied = |along, across| {
        let (x, y) = point(along, across);
        mask.as_raw()[y * w + x] >= EDGE
    };
    for line in lines {
        let em = line.len();
        if em < 5 {
            continue;
        }
        let profile: Vec<_> = (0..if vertical { h } else { w })
            .map(|a| line.clone().filter(|&b| occupied(a, b)).count())
            .collect();
        let mut extent: Option<Span> = None;
        let tight = |cell: &Span| {
            let mut across = line
                .clone()
                .filter(|&b| cell.clone().any(|a| occupied(a, b)));
            let start = across.next().unwrap();
            start..across.next_back().unwrap_or(start) + 1
        };
        let (body, brackets) = if vertical {
            (line.clone(), Vec::new())
        } else {
            reference_layout(&profile, &line, &mask, tight)
        };
        for cell in cells(&profile, &body, vertical, &mask, tight, &brackets)? {
            let side = cell.along.len().max(cell.across.len());
            if side < 3 && !matches!(cell.ch, '・' | '。' | '、') {
                continue;
            }
            extent.get_or_insert_with(|| cell.along.clone()).end = cell.along.end;
            if text.len() >= limit {
                return Err(LARGE);
            }
            let ch = if side * 2 < em && cell.ch == '〇' {
                '。'
            } else {
                kana_size(&cell, text.last().copied(), &body, vertical)
            };
            text.push(ch);
        }
        if let Some(along) = extent {
            layout.push(Line {
                band: line,
                along,
                end: text.len(),
            });
        }
    }
    if text.is_empty() {
        Err(EMPTY)
    } else {
        let mut reading = Reading::new(text, &layout);
        // Keep context across soft wraps, but isolate separate paragraphs.
        let mut start = 0;
        for &(end, paragraph) in &reading.breaks {
            if paragraph {
                resolve_script(&mut reading.glyphs[start..end]);
                start = end;
            }
        }
        resolve_script(&mut reading.glyphs[start..]);
        Ok(reading)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn smart_wraps_and_paragraphs() {
        // Ink positions and the two mid-sentence wraps from the dark screenshot.
        let reading = Reading::new(
            "行っていた。突然、彼女は、祓い清めた。".chars().collect(),
            &[
                Line {
                    band: 68..97,
                    along: 47..1283,
                    end: 7,
                },
                Line {
                    band: 120..149,
                    along: 47..1296,
                    end: 11,
                },
                Line {
                    band: 172..201,
                    along: 47..933,
                    end: 19,
                },
            ],
        );
        assert_eq!(
            reading.format(LineBreaks::Smart),
            "行っていた。突然、彼女は、祓い清めた。"
        );
        assert_eq!(
            reading.format(LineBreaks::Preserve),
            "行っていた。突\n然、彼女\nは、祓い清めた。"
        );

        let mut paragraphs = Reading::new(
            "空を見上げた。次の朝".chars().collect(),
            &[
                Line {
                    band: 0..30,
                    along: 0..200,
                    end: 7,
                },
                Line {
                    band: 45..75,
                    along: 0..90,
                    end: 10,
                },
            ],
        );
        assert_eq!(
            paragraphs.format(LineBreaks::Smart),
            "空を見上げた。\n次の朝"
        );
        paragraphs.edit("夜空を見上げた。\n次の朝");
        assert_eq!(
            paragraphs.format(LineBreaks::Remove),
            "夜空を見上げた。次の朝"
        );
        assert_eq!(
            paragraphs.format(LineBreaks::Preserve),
            "夜空を見上げた。\n次の朝"
        );
    }

    #[test]
    fn paragraph_placement_in_either_direction() {
        for (first, second, along, keep) in [
            (0..30, 50..80, 0..300, false),
            (50..80, 0..30, 0..300, false),
            (0..30, 50..80, 30..300, true),
            (0..30, 85..115, 0..300, true),
            (85..115, 0..30, 0..300, true),
            (0..30, 50..80, 0..400, true),
        ] {
            let reading = Reading::new(
                vec!['突', '然'],
                &[
                    Line {
                        band: first,
                        along: 0..300,
                        end: 1,
                    },
                    Line {
                        band: second,
                        along,
                        end: 2,
                    },
                ],
            );
            assert_eq!(
                reading.format(LineBreaks::Smart),
                if keep { "突\n然" } else { "突然" }
            );
        }
    }

    #[test]
    fn print_layouts() {
        for (png, expected) in [
            (
                &include_bytes!("../assets/ocr-horizontal.png")[..],
                "猫が魚を食べました。\n明日は学校へ行く",
            ),
            (
                &include_bytes!("../assets/ocr-vertical.png")[..],
                "東京駅\n新幹線",
            ),
            (
                &include_bytes!("../assets/ocr-mincho.png")[..],
                "第3838回\n目と日、日と目\n2026年12月30日",
            ),
        ] {
            let gray = image::load_from_memory(png).unwrap().to_luma8();
            let reading = recognize(&gray, Direction::Auto, 500).unwrap();
            assert_eq!(reading.format(LineBreaks::Preserve), expected);
            assert_eq!(
                reading.format(LineBreaks::Remove),
                expected.replace('\n', "")
            );
            assert_eq!(recognize(&gray, Direction::Auto, 2), Err(LARGE));
        }
    }

    #[test]
    fn small_print_on_light_and_dark_backgrounds() {
        for png in [
            &include_bytes!("../assets/ocr-small-12.png")[..],
            &include_bytes!("../assets/ocr-small-16.png")[..],
        ] {
            let mut gray = image::load_from_memory(png).unwrap().to_luma8();
            for _ in 0..2 {
                let reading = recognize(&gray, Direction::Auto, 500).unwrap();
                assert_eq!(
                    reading.format(LineBreaks::Preserve),
                    "日本語の辞書\n東京駅から電車に乗る。\n第123回\nニュースを読む\nNHKとABC"
                );
                imageops::invert(&mut gray);
            }
        }
    }

    #[test]
    fn line_gaps_outweigh_page_shape() {
        let bands = [0..14, 24..38, 48..62, 72..86];
        let solid = 0..56;
        let single = std::slice::from_ref(&solid);
        assert!(!vertical_layout(&bands, single, 56, 86));
        assert!(vertical_layout(single, &bands, 86, 56));
        // The same gaps between individual characters of one line.
        assert!(vertical_layout(&bands, single, 14, 86));
        assert!(!vertical_layout(single, &bands, 86, 14));
    }

    #[test]
    fn touching_projections_in_both_directions() {
        // No empty column, but the ink on either side of column 8 lies
        // on different rows. The narrower first part is off centre.
        let mask = GrayImage::from_fn(18, 15, |x, y| {
            image::Luma([if (x < 8) == (y < 7) { 255 } else { 0 }])
        });
        let profile: Vec<_> = (0..18).map(|i| if i < 8 { 7 } else { 8 }).collect();
        for (image, vertical) in [(&mask, false), (&imageops::rotate90(&mask), true)] {
            assert_eq!(
                split_runs(&profile, &(0..15), vertical, image).unwrap(),
                [0..8, 8..18]
            );
        }
    }

    #[test]
    fn references_keep_their_own_baseline() {
        let mut gray = image::load_from_memory(include_bytes!("../assets/ocr-references.png"))
            .unwrap()
            .to_luma8();
        let expected = "ついている[14]と書いてある。\n日本語[注釈2]の辞書\n電車は[3]時速90km/h\n【交通】AIとJR";
        let count = expected.replace('\n', "").chars().count();
        for _ in 0..2 {
            let result = recognize(&gray, Direction::Auto, count).unwrap();
            assert_eq!(result.format(LineBreaks::Preserve), expected);
            assert_eq!(recognize(&gray, Direction::Auto, count - 1), Err(LARGE));
            imageops::invert(&mut gray);
        }
    }

    #[test]
    fn separate_lines_with_descenders_and_raised_text() {
        let mut profile = vec![1; 71];
        profile[32..41].fill(0);
        assert_eq!(bands(&profile), [0..32, 41..71]);
        profile[2..5].fill(0);
        assert_eq!(bands(&profile), [0..32, 41..71]);
    }

    #[test]
    fn mixed_latin_letter_heights() {
        let mut cells: Vec<_> = "EXpreSS、Al"
            .chars()
            .zip([12, 9, 12, 9, 9, 9, 9, 4, 12, 12])
            .enumerate()
            .map(|(i, (ch, height))| Cell {
                ch,
                along: i * 10..i * 10 + 8,
                across: 12 - height..12,
            })
            .collect();
        latin_case(&mut cells);
        assert_eq!(
            cells.iter().map(|c| c.ch).collect::<String>(),
            "Express、AI"
        );
    }

    #[test]
    fn tall_mixed_print() {
        let mut gray = image::load_from_memory(include_bytes!("../assets/ocr-mixed.png"))
            .unwrap()
            .to_luma8();
        let expected = [
            "東京駅からJRに乗る。",
            "路線バスで市中心部へ",
            "「チケット」と「カード」",
            "外部の組織と協力する",
            "小さいジャムとスープ",
            "ワインとアイスを買う",
            "税率は9.9％です。",
            "ネットワークを調べる",
            "ニュースを読む",
            "「テスト」を始めます。",
            "チョコレートとケーキ",
        ]
        .join("\n");
        for direction in [Direction::Auto, Direction::Horizontal] {
            let result = recognize(&gray, direction, 500).unwrap();
            assert_eq!(result.format(LineBreaks::Preserve), expected);
            imageops::invert(&mut gray);
        }
    }

    #[test]
    fn similar_characters_in_context() {
        let mut chars: Vec<_> =
            "卜マト、二ュース、ス一プ、ー人、7o代、第二ラウンド、出口ゲート、力一ド、メ一力一、亅R"
                .chars()
                .collect();
        resolve_script(&mut chars);
        assert_eq!(
            chars.into_iter().collect::<String>(),
            "トマト、ニュース、スープ、一人、70代、第二ラウンド、出口ゲート、カード、メーカー、JR"
        );
    }

    #[test]
    fn blank_images() {
        for value in [0, 127, 255] {
            assert_eq!(
                recognize(
                    &GrayImage::from_pixel(40, 40, image::Luma([value])),
                    Direction::Auto,
                    500
                ),
                Err(EMPTY)
            );
        }
    }

    #[test]
    #[ignore = "generate with tools/train_ocr.py --fixtures"]
    fn benchmark() {
        let folder = std::path::Path::new("target/ocr-validation");
        let mut hits = 0;
        let mut count = 0;
        let mut elapsed = std::time::Duration::ZERO;
        for line in std::fs::read_to_string(folder.join("lines.tsv"))
            .unwrap()
            .lines()
        {
            let (file, expected) = line.split_once('\t').unwrap();
            let gray = image::open(folder.join(file)).unwrap().to_luma8();
            let start = std::time::Instant::now();
            let result = recognize(&gray, Direction::Auto, 500)
                .unwrap_or_default()
                .format(LineBreaks::Preserve)
                .replace('\n', "|");
            elapsed += start.elapsed();
            count += 1;
            if result == expected {
                hits += 1
            } else {
                println!("{file} {expected} -> {result}")
            }
        }
        println!("{hits}/{count} exact, mean {:?}", elapsed / count);
    }
}
