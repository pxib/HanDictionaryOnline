//! Printed Japanese OCR. Layout uses projections of the foreground mask.
//! The classifier sees the original antialiased ink, always upright.
use crate::classifier::Classifier;
use image::{GrayImage, imageops};
use std::{collections::HashSet, ops::Range, sync::LazyLock};

static PRINT: LazyLock<Classifier> = LazyLock::new(|| {
    #[repr(align(4))]
    struct Aligned<const N: usize>([u8; N]);
    const DATA: &[u8] = include_bytes!("../assets/ocr-model.bin");
    static BYTES: Aligned<{ DATA.len() }> = Aligned(*include_bytes!("../assets/ocr-model.bin"));
    assert!(BYTES.0.starts_with(b"OCR1"));
    Classifier::load(&BYTES.0[4..], false)
});

static LATIN: LazyLock<Classifier> = LazyLock::new(|| {
    #[repr(align(4))]
    struct Aligned<const N: usize>([u8; N]);
    const DATA: &[u8] = include_bytes!("../assets/ocr-latin-model.bin");
    static BYTES: Aligned<{ DATA.len() }> =
        Aligned(*include_bytes!("../assets/ocr-latin-model.bin"));
    assert!(BYTES.0.starts_with(b"OCR1"));
    let model = Classifier::load(&BYTES.0[4..], false);
    assert_eq!(model.labels[0], '\0');
    model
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

fn chromatic_grayscale(width: u32, height: u32, rgb_at: impl Fn(usize, usize) -> [u8; 3]) -> GrayImage {
    let (w, h) = (width as usize, height as usize);
    let mut sum = 0u64;
    for y in 0..h {
        for x in 0..w {
            let [r, g, b] = rgb_at(x, y);
            sum += (77 * u64::from(r) + 150 * u64::from(g) + 29 * u64::from(b)) / 256;
        }
    }
    let count = (w * h).max(1) as u64;
    let light_bg = sum >= count * 128;
    GrayImage::from_fn(width, height, |x, y| {
        let [r, g, b] = rgb_at(x as usize, y as usize);
        let l = ((77 * u32::from(r) + 150 * u32::from(g) + 29 * u32::from(b)) / 256) as u8;
        // Leave pale ClearType antialiasing fringes at exact luma. Only boost
        // solid saturated interior ink (e.g. blue/red links).
        let v = if light_bg && l < 165 {
            ((u16::from(l) + u16::from(r.min(g).min(b))) / 2) as u8
        } else if !light_bg && l > 90 {
            ((u16::from(l) + u16::from(r.max(g).max(b))) / 2) as u8
        } else {
            l
        };
        image::Luma([v])
    })
}

pub fn grayscale_from_rgba(width: usize, height: usize, pixels: &[egui::Color32]) -> GrayImage {
    chromatic_grayscale(width as u32, height as u32, |x, y| {
        // egui stores premultiplied RGBA. Composite transparency on white.
        let [r, g, b, a] = pixels[y * width + x].to_array().map(u32::from);
        [
            (r + 255 - a).min(255) as u8,
            (g + 255 - a).min(255) as u8,
            (b + 255 - a).min(255) as u8,
        ]
    })
}

#[cfg(test)]
pub(crate) fn grayscale_from_rgb(img: &image::RgbImage) -> GrayImage {
    chromatic_grayscale(img.width(), img.height(), |x, y| {
        img.get_pixel(x as u32, y as u32).0
    })
}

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
    let global_span = (paper - ink).abs();
    if global_span < 24. {
        return Err(EMPTY);
    }
    let (w, h) = (gray.width() as usize, gray.height() as usize);
    if w >= 96 && h >= 48 {
        const TILE: usize = 32;
        let nx = w.div_ceil(TILE);
        let ny = h.div_ceil(TILE);
        let light_paper = paper > ink;
        let mut tiles = vec![paper; nx * ny];
        let raw = gray.as_raw();
        for ty in 0..ny {
            let y0 = ty * TILE;
            let y1 = (y0 + TILE).min(h);
            for tx in 0..nx {
                let x0 = tx * TILE;
                let x1 = (x0 + TILE).min(w);
                let mut th = [0u32; 256];
                let mut count = 0u32;
                for y in y0..y1 {
                    for &v in &raw[y * w + x0..y * w + x1] {
                        th[v as usize] += 1;
                        count += 1;
                    }
                }
                let target = if light_paper {
                    count.saturating_mul(85) / 100
                } else {
                    count.saturating_mul(15) / 100
                };
                let mut acc = 0u32;
                let mut bg = paper;
                for (val, &c) in th.iter().enumerate() {
                    acc += c;
                    if acc >= target.max(1) {
                        bg = val as f64;
                        break;
                    }
                }
                let lo = th.iter().position(|&c| c > 0).unwrap_or(0) as f64;
                let hi = th.iter().rposition(|&c| c > 0).unwrap_or(0) as f64;
                if hi - lo < 24. && (bg - ink).abs() < 24. {
                    bg = paper;
                }
                tiles[ty * nx + tx] = bg;
            }
        }
        let mut sorted = tiles.clone();
        sorted.sort_by(f64::total_cmp);
        let p10 = sorted[sorted.len() / 10];
        let p90 = sorted[sorted.len() * 9 / 10];
        if p90 - p10 >= 16.0 {
            let sign = if ink < paper { -1.0 } else { 1.0 };
            let min_denom = global_span.max(24.0);
            let mut mask = gray.clone();
            let dst = mask.as_mut();
            for y in 0..h {
                let gy = ((y as f64 + 0.5) / TILE as f64 - 0.5).clamp(0.0, (ny - 1) as f64);
                let ty0 = gy.floor() as usize;
                let ty1 = (ty0 + 1).min(ny - 1);
                let fy = gy - ty0 as f64;
                for x in 0..w {
                    let gx = ((x as f64 + 0.5) / TILE as f64 - 0.5).clamp(0.0, (nx - 1) as f64);
                    let tx0 = gx.floor() as usize;
                    let tx1 = (tx0 + 1).min(nx - 1);
                    let fx = gx - tx0 as f64;
                    let top = tiles[ty0 * nx + tx0] * (1.0 - fx) + tiles[ty0 * nx + tx1] * fx;
                    let bot = tiles[ty1 * nx + tx0] * (1.0 - fx) + tiles[ty1 * nx + tx1] * fx;
                    let local_paper = top * (1.0 - fy) + bot * fy;
                    let mut denom = ink - local_paper;
                    if denom.abs() < min_denom || denom * sign <= 0.0 {
                        denom = sign * min_denom;
                    }
                    let v = f64::from(raw[y * w + x]);
                    dst[y * w + x] = ((v - local_paper) * 225. / denom).clamp(0., 255.) as u8;
                }
            }
            return Ok(mask);
        }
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
    margin: f32,
    top: [(char, f32); 3],
}

impl Cell {
    fn synthetic(along: Span, across: Span, ch: char) -> Self {
        Self {
            along,
            across,
            ch,
            margin: 10.0,
            top: [(ch, 10.0), (' ', 0.0), (' ', 0.0)],
        }
    }
}

struct Prediction {
    top: [(char, f32); 3],
}

impl Prediction {
    fn ch(&self) -> char {
        self.top[0].0
    }

    fn margin(&self) -> f32 {
        self.top[0].1 - self.top[1].1
    }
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
            opening = Some(Cell::synthetic(along, across, '['));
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
            brackets.push(Cell::synthetic(along, across, ']'));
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
        '(' | ')' => (0.30, 0.95),
        '"' | '“' | '”' => (0.35, 0.32),
        '\'' => (0.18, 0.32),
        '.' | ',' => (0.18, 0.22),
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
                || (adjacent && run.len() * 10 >= em * 7)
                || (!vertical && space && run.len() * 2 > em))
        {
            let mid = run.start + run.len() / 2;
            let (cut, ink) = (run.start + inset..=run.end - inset)
                .map(|j| (j, bridge(j)))
                .min_by_key(|&(j, ink)| ink + j.abs_diff(mid) * 3)
                .unwrap();
            if wide
                || ink == 0
                || ((space || run.len() * 10 >= em * 7) && ink < usize::from(EDGE))
            {
                let mut rows = line
                    .clone()
                    .filter(|&y| run.clone().any(|x| mask.as_raw()[y * stride + x] >= EDGE));
                let pct = !vertical
                    && !wide
                    && run.len() * 10 < em * 9
                    && rows.next().is_some_and(|y0| {
                        let y1 = rows.next_back().unwrap_or(y0) + 1;
                        classify(mask, run.clone(), y0..y1).ch() == '％'
                    });
                if !pct {
                    parts.push(run.start..cut);
                    parts.push(cut..run.end);
                    continue;
                }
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
            let pred = classify(mask, x.clone(), y.clone());
            let mut ch = pred.ch();
            let margin = pred.margin();
            let prev = path[start].2.as_ref();
            if !vertical {
                let after_letter = prev
                    .is_some_and(|p| p.ch.is_ascii_alphabetic() && x.start - p.along.end <= em / 4);
                let space_left = start == 0 || x.start.saturating_sub(parts[start - 1].end) >= em / 4;
                let space_right = end == parts.len() || parts[end].start.saturating_sub(x.end) >= em / 4;
                ch = match ch {
                    '丿' | '／'
                        if y.len() * 5 >= em * 4
                            && x.len() * 2 <= em
                            && ((after_letter
                                && end < parts.len()
                                && parts[end].start - x.end <= em / 4)
                                || (space_left && space_right)) =>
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
            let geometry =
                shape_cost(ch, x.len() as f32 / em as f32, y.len() as f32 / em as f32);
            // Aligned Latin letters can otherwise merge into a plausible kanji.
            // Require separate ink or strong evidence for a touching pair, and
            // veto pairs rejected by the dedicated Latin classifier or whose
            // combined box strongly reads as a single kanji (e.g. 川 -> NI).
            let separated = start == 0 || parts[start - 1].end < along.start;
            let mut latin = (separated || margin >= 3.)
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
            if latin
                && (ch.is_ascii_uppercase() || matches!(ch, 'l' | 'i'))
                && prev.is_some_and(|p| p.ch.is_ascii_uppercase() || p.ch == '亅')
            {
                let p = prev.unwrap();
                let lp = classify_latin(mask, x.clone(), y.clone());
                let pp = classify_latin(mask, p.along.clone(), p.across.clone());
                if lp.ch == '\0'
                    || lp.score - lp.reject_score < 1.5
                    || pp.ch == '\0'
                    || pp.score - pp.reject_score < 1.5
                {
                    latin = false;
                } else {
                    let prev_prev = path[path[start].1].2.as_ref();
                    let isolated_left = prev_prev.is_none_or(|pp_cell| {
                        !pp_cell.ch.is_ascii_alphabetic()
                            || p.along.start.saturating_sub(pp_cell.along.end) > em / 3
                    });
                    let mx = p.along.start..x.end;
                    let my = p.across.start.min(y.start)..p.across.end.max(y.end);
                    if isolated_left && mx.len() * 10 <= em * 11 {
                        let merged = classify(mask, mx, my);
                        if matches!(merged.ch(), '一'..='龯') && merged.margin() >= 4.0 {
                            latin = false;
                        }
                    }
                }
            }
            // An opening bracket leaves space on the left of its square,
            // and a closing bracket on the right. Also allow smaller inline
            // parentheses when they sit cleanly against their neighbor.
            let space_before = start == 0 || (along.start - parts[start - 1].end) * 2 >= em;
            let space_after = end == parts.len() || (parts[end].start - along.end) * 2 >= em;
            let inline_paren = !vertical
                && width * 2 <= em
                && y.len() * 2 >= em
                && margin >= 4.0
                && ((ch == '）'
                    && (end == parts.len()
                        || parts[end].start.saturating_sub(along.end) >= em / 4))
                    || (ch == '（'
                        && (start == 0
                            || along.start.saturating_sub(parts[start - 1].end) >= em / 4)));
            let bracket = (!vertical
                && width * 2 <= em
                && y.len() * 3 >= em * 2
                && ((matches!(ch, '」' | '』' | '）' | '】') && space_after)
                    || (matches!(ch, '「' | '『' | '（' | '【') && space_before)))
                || inline_paren;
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
                path[start].0
                    + 0.055
                    + geometry
                    + (0.22 - 0.025 * margin).max(0.)
                    + 1.3 * (gap as f32 / em as f32).powi(2)
            };
            if cost < best.0 {
                let mut top = pred.top;
                top[0].0 = ch;
                best = (
                    cost,
                    start,
                    Some(Cell {
                        along,
                        across,
                        ch,
                        margin,
                        top,
                    }),
                )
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
        latin_case(&mut result, line.len());
        refine_latin_spans(&mut result, line, mask);
    }
    rescore_with_vocab(&mut result);
    Ok(result)
}

struct LatinPred {
    ch: char,
    score: f32,
    reject_score: f32,
    margin: f32,
}

fn rasterize(mask: &GrayImage, x: Span, y: Span) -> [f32; 576] {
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
    raster
}

fn classify_latin(mask: &GrayImage, x: Span, y: Span) -> LatinPred {
    let raster = rasterize(mask, x, y);
    let (logits, _) = LATIN.infer(&raster);
    let reject_score = logits[0];
    let mut top = [(' ', f32::NEG_INFINITY); 2];
    for (&ch, &score) in LATIN.labels.iter().zip(logits.iter()) {
        if score > top[0].1 {
            top[1] = top[0];
            top[0] = (ch, score);
        } else if score > top[1].1 {
            top[1] = (ch, score);
        }
    }
    LatinPred {
        ch: top[0].0,
        score: top[0].1,
        reject_score,
        margin: top[0].1 - top[1].1,
    }
}

fn deskew_crop(mask: &GrayImage, along: Span, band: Span, shear: f32) -> GrayImage {
    let src_w = mask.width() as usize;
    let src_h = mask.height() as usize;
    let band_h = band.len();
    let pad = if shear.abs() > 0.0 {
        ((band_h as f32 * shear.abs()).ceil() as usize) + 2
    } else {
        0
    };
    let out_w = along.len() + 2 * pad;
    let out_h = band_h;
    let y_mid = (out_h as f32 - 1.0) * 0.5;
    let raw = mask.as_raw();
    GrayImage::from_fn(out_w as u32, out_h as u32, |dx, dy| {
        let sy = band.start + dy as usize;
        if sy >= src_h {
            return image::Luma([0]);
        }
        // Pull the top of forward-leaning italic strokes left to upright.
        let sx = (along.start as f32) + (dx as f32 - pad as f32) - (dy as f32 - y_mid) * shear;
        let x0 = sx.floor() as isize;
        let fx = sx - x0 as f32;
        let sample = |ix: isize| -> f32 {
            if ix >= 0 && (ix as usize) < src_w {
                f32::from(raw[sy * src_w + ix as usize])
            } else {
                0.0
            }
        };
        let v = sample(x0) * (1.0 - fx) + sample(x0 + 1) * fx;
        image::Luma([v.clamp(0.0, 255.0) as u8])
    })
}

fn decode_latin_crop(
    crop: &GrayImage,
    em: usize,
    base_x: usize,
    base_y: usize,
    pad: usize,
) -> Option<(Vec<Cell>, f32)> {
    let w = crop.width() as usize;
    let h = crop.height() as usize;
    if w < 2 || h < 2 {
        return None;
    }
    let raw = crop.as_raw();
    let profile: Vec<usize> = (0..w)
        .map(|x| (0..h).filter(|&y| raw[y * w + x] >= EDGE).count())
        .collect();
    let tight = |span: &Span| -> Option<Span> {
        let mut rows = (0..h).filter(|&y| span.clone().any(|x| raw[y * w + x] >= EDGE));
        let start = rows.next()?;
        Some(start..rows.next_back().unwrap_or(start) + 1)
    };
    let bridge = |cut: usize| -> usize {
        (0..h)
            .map(|y| {
                raw[y * w + cut]
                    .min(raw[y * w + cut - 1])
                    .saturating_sub(EDGE / 2) as usize
            })
            .sum()
    };
    let inset = (em / 6).max(1);
    let mut parts: Vec<Span> = Vec::new();
    let mut queue = runs(&profile);
    let mut idx = 0;
    while idx < queue.len() {
        let run = queue[idx].clone();
        idx += 1;
        let Some(across) = tight(&run) else {
            continue;
        };
        let lowercase_h = across.len() * 4 <= em * 3;
        let max_w = if lowercase_h {
            em * 62 / 100
        } else {
            em * 75 / 100
        };
        if run.len() > max_w && run.len() > 2 * inset {
            let mid = run.start + run.len() / 2;
            let (cut, _) = (run.start + inset..=run.end - inset)
                .map(|j| (j, bridge(j)))
                .min_by_key(|&(j, ink)| ink + j.abs_diff(mid) * 2)
                .unwrap();
            queue.insert(idx, cut..run.end);
            queue.insert(idx, run.start..cut);
        } else {
            parts.push(run);
        }
    }
    if parts.is_empty() || parts.len() > 256 {
        return None;
    }
    let mut path = vec![(f32::INFINITY, 0usize, 0.0f32, None::<Cell>); parts.len() + 1];
    path[0] = (0.0, 0, 0.0, None);
    for end in 1..=parts.len() {
        for start in (end.saturating_sub(3)..end).rev() {
            let along = parts[start].start..parts[end - 1].end;
            if start + 1 != end && along.len() * 10 > em * 11 {
                break;
            }
            let Some(across) = tight(&along) else {
                continue;
            };
            let pred = classify_latin(crop, along.clone(), across.clone());
            let adv = pred.score - pred.reject_score;
            if pred.ch == '\0' || adv <= 0.0 {
                continue;
            }
            let geometry = shape_cost(
                pred.ch,
                along.len() as f32 / em as f32,
                across.len() as f32 / em as f32,
            );
            let weak_penalty = (1.0 - adv).max(0.0) * 0.35;
            let cost = path[start].0
                + 0.08
                + geometry
                + weak_penalty
                - 0.04 * adv.min(8.0)
                + (0.18 - 0.02 * pred.margin).max(0.0);
            if path[start].0.is_finite() && cost < path[end].0 {
                let mapped_x = (base_x + along.start).saturating_sub(pad)
                    ..(base_x + along.end).saturating_sub(pad);
                let mapped_y = (base_y + across.start)..(base_y + across.end);
                path[end] = (
                    cost,
                    start,
                    path[start].2 + adv,
                    Some(Cell::synthetic(mapped_x, mapped_y, pred.ch)),
                );
            }
        }
    }
    if !path[parts.len()].0.is_finite() {
        return None;
    }
    let total_adv = path[parts.len()].2;
    let mut cells = Vec::new();
    let mut end = parts.len();
    while end > 0 {
        let start = path[end].1;
        cells.push(path[end].3.take()?);
        end = start;
    }
    cells.reverse();
    latin_case(&mut cells, em);
    let avg_adv = total_adv / cells.len() as f32;
    Some((cells, avg_adv))
}

fn is_jp_delimiter(ch: char) -> bool {
    matches!(
        ch,
        '「' | '」' | '『' | '』' | '、' | '。' | '・' | '[' | ']' | '【' | '】'
    )
}

fn is_latin_or_punct(ch: char) -> bool {
    ch.is_ascii_alphanumeric() || matches!(ch, '"' | '\'' | '(' | ')' | '-' | '/' | '.' | ',')
}

fn refine_latin_spans(cells: &mut Vec<Cell>, band: &Span, mask: &GrayImage) {
    let em = band.len();
    if cells.len() < 2 || em < 6 {
        return;
    }
    let mut spans: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i < cells.len() {
        if !cells[i].ch.is_ascii_alphabetic() {
            i += 1;
            continue;
        }
        let mut start = i;
        while start > 0 {
            let prev = &cells[start - 1];
            let gap = cells[start].along.start.saturating_sub(prev.along.end);
            if gap > em || is_jp_delimiter(prev.ch) {
                break;
            }
            if matches!(prev.ch, '（' | '）') && prev.margin >= 3.5 {
                break;
            }
            let sandwiched = start >= 2
                && cells[start - 2].ch.is_ascii_alphabetic()
                && !is_jp_delimiter(cells[start - 2].ch);
            if is_latin_or_punct(prev.ch) || prev.margin < 5.0 || sandwiched {
                start -= 1;
            } else {
                break;
            }
        }
        let mut end = i + 1;
        while end < cells.len() {
            let next = &cells[end];
            let gap = next.along.start.saturating_sub(cells[end - 1].along.end);
            if gap > em || is_jp_delimiter(next.ch) {
                break;
            }
            if matches!(next.ch, '（' | '）') && next.margin >= 3.5 {
                break;
            }
            let sandwiched = end + 1 < cells.len()
                && cells[end + 1].ch.is_ascii_alphabetic()
                && !is_jp_delimiter(cells[end + 1].ch);
            if is_latin_or_punct(next.ch) || next.margin < 5.0 || sandwiched {
                end += 1;
            } else {
                break;
            }
        }
        // Trim any trailing/leading high-confidence Japanese delimiters or parens.
        while start < end
            && (is_jp_delimiter(cells[start].ch)
                || (matches!(cells[start].ch, '（' | '）') && cells[start].margin >= 3.5))
        {
            start += 1;
        }
        while end > start
            && (is_jp_delimiter(cells[end - 1].ch)
                || (matches!(cells[end - 1].ch, '（' | '）') && cells[end - 1].margin >= 3.5))
        {
            end -= 1;
        }
        i = end.max(i + 1);
        if end <= start {
            continue;
        }
        let slice = &cells[start..end];
        let span_width = slice.last().unwrap().along.end - slice.first().unwrap().along.start;
        if span_width < em * 3 / 2 {
            continue;
        }
        let has_ascii_letter = slice.iter().any(|c| c.ch.is_ascii_alphabetic());
        if !has_ascii_letter {
            continue;
        }
        let has_corrupted = slice
            .iter()
            .any(|c| !is_latin_or_punct(c.ch) || matches!(c.ch, '“' | '”' | '…'));
        let latin_count = slice.iter().filter(|c| c.ch.is_ascii_alphabetic()).count();
        let has_suspect_latin = latin_count >= 4
            && slice.iter().any(|c| {
                c.margin < 2.8
                    || (c.ch.is_ascii_lowercase() && c.along.len() * 10 > em * 6)
            });
        if has_corrupted || has_suspect_latin {
            spans.push((start, end));
        }
    }

    for (start, end) in spans.into_iter().rev() {
        let x0 = cells[start].along.start;
        let x1 = cells[end - 1].along.end;
        let span_w = x1 - x0;
        let pad_d = ((band.len() as f32 * 0.22).ceil() as usize) + 2;
        let upright_crop = deskew_crop(mask, x0..x1, band.clone(), 0.0);
        let deskew_crop_img = deskew_crop(mask, x0..x1, band.clone(), 0.22);
        let up = decode_latin_crop(&upright_crop, em, x0, band.start, 0);
        let mut dk = decode_latin_crop(&deskew_crop_img, em, x0, band.start, pad_d);
        if up.is_none() && dk.is_none() {
            let pad_d2 = ((band.len() as f32 * 0.28).ceil() as usize) + 2;
            let dk_img2 = deskew_crop(mask, x0..x1, band.clone(), 0.28);
            dk = decode_latin_crop(&dk_img2, em, x0, band.start, pad_d2);
        }
        let chosen = match (up, dk) {
            (Some(u), Some(d)) if d.1 > u.1 + 0.5 => Some(d),
            (Some(u), _) => Some(u),
            (None, Some(d)) => Some(d),
            (None, None) => None,
        };
        let Some((decoded, avg_adv)) = chosen else {
            continue;
        };
        let max_len = span_w / (em / 6).max(2) + 2;
        if avg_adv >= 2.5 && decoded.len() >= 2 && decoded.len() <= max_len {
            cells.splice(start..end, decoded);
        }
    }
}

static VOCAB: LazyLock<HashSet<&'static str>> = LazyLock::new(|| {
    include_str!("../assets/ja_50k.txt")
        .lines()
        .filter_map(|line| {
            let (word, _) = line.rsplit_once(' ')?;
            let len = word.chars().count();
            ((2..=6).contains(&len) && word.chars().any(|c| matches!(c, '一'..='龯' | 'ァ'..='ヺ')))
                .then_some(word)
        })
        .collect()
});

fn is_japanese_glyph(ch: char) -> bool {
    matches!(ch, 'ぁ'..='ヿ' | '一'..='龯' | '々')
}

fn rescore_with_vocab(cells: &mut [Cell]) {
    if cells.len() < 2 {
        return;
    }
    let support = |chars: &[char], idx: usize, candidate: char| -> f32 {
        let mut best = 0.0f32;
        let mut buf = String::with_capacity(16);
        for len in 2..=4usize {
            let bonus = match len {
                2 => 2.0,
                3 => 3.0,
                _ => 3.5,
            };
            let start_min = idx.saturating_sub(len - 1);
            let start_max = idx.min(chars.len().saturating_sub(len));
            for start in start_min..=start_max {
                if start + len > chars.len() {
                    continue;
                }
                buf.clear();
                for (pos, &orig) in chars[start..start + len].iter().enumerate() {
                    buf.push(if start + pos == idx { candidate } else { orig });
                }
                if VOCAB.contains(buf.as_str()) {
                    best = best.max(bonus);
                }
            }
        }
        best
    };
    let chars: Vec<char> = cells.iter().map(|c| c.ch).collect();
    let mut updates = Vec::new();
    for (i, cell) in cells.iter().enumerate() {
        if cell.margin >= 3.5 || !is_japanese_glyph(cell.ch) {
            continue;
        }
        let base_score = cell.top[0].1;
        let base_support = support(&chars, i, cell.ch);
        if base_support >= 3.0 {
            continue;
        }
        let mut chosen = (cell.ch, base_score + base_support);
        for &(cand, score) in &cell.top[1..] {
            if cand == cell.ch || !is_japanese_glyph(cand) || base_score - score > 3.5 {
                continue;
            }
            let cand_support = support(&chars, i, cand);
            if cand_support > base_support && score + cand_support > chosen.1 + 0.5 {
                chosen = (cand, score + cand_support);
            }
        }
        if chosen.0 != cell.ch {
            updates.push((i, chosen.0));
        }
    }
    for (i, ch) in updates {
        cells[i].ch = ch;
    }
}

// Resizing erases the difference between e.g. S and s. Recover it only
// where a word has clear evidence for both cap height and x-height, or
// where every letter sits strictly at x-height alongside lowercase anchors.
fn latin_case(cells: &mut [Cell], em: usize) {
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
        if short * 6 > tall * 5 {
            let tol = (short / 8).max(1);
            if em > 0 && tall * 10 <= em * 6 && tall <= short + tol {
                for c in word {
                    if "COSVXZ".contains(c.ch.to_ascii_uppercase()) && height(c) <= short + tol {
                        c.ch = c.ch.to_ascii_lowercase();
                    }
                }
            }
            continue;
        }
        if short * 2 < tall {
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

fn classify(mask: &GrayImage, x: Span, y: Span) -> Prediction {
    let raster = rasterize(mask, x.clone(), y.clone());
    let (logits, _) = PRINT.infer(&raster);
    let mut top = [(' ', f32::NEG_INFINITY); 3];
    for ((&ch, score), &bonus) in PRINT.labels.iter().zip(logits).zip(PRIOR.iter()) {
        let score = score + bonus;
        if score > top[0].1 {
            top[2] = top[1];
            top[1] = top[0];
            top[0] = (ch, score);
        } else if score > top[1].1 {
            top[2] = top[1];
            top[1] = (ch, score);
        } else if score > top[2].1 {
            top[2] = (ch, score);
        }
    }
    let promote = |top: &mut [(char, f32); 3], target: char| {
        if let Some(pos) = top.iter().position(|&(c, _)| c == target) {
            if pos > 0 {
                let score = top[0].1;
                top.swap(0, pos);
                top[0].1 = score;
            }
        } else {
            top[0].0 = target;
        }
    };
    // At small sizes the serifs of a 3 can look like closed loops on
    // the resized raster. An 8 needs a left stroke in both lobes.
    if top[0].0 == '8' && x.len() >= 5 && y.len() >= 10 {
        let open = |rows: Span| {
            rows.into_iter().any(|row| {
                (x.start..x.start + x.len() / 2)
                    .all(|col| mask.as_raw()[row * mask.width() as usize + col] < EDGE / 2)
            })
        };
        let inset = y.len() / 5;
        let mid = y.start + y.len() / 2;
        if open(y.start + inset..mid - 1) && open(mid + 1..y.end - inset) {
            promote(&mut top, '3');
        }
    }
    // Thin Mincho strokes make 日 and 目 almost identical after resizing.
    // Check the original horizontal strokes, away from the two side bars.
    if matches!(top[0].0, '日' | '目') && x.len() >= 6 && y.len() >= 10 {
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
        match bars {
            3 => promote(&mut top, '日'),
            4 => promote(&mut top, '目'),
            _ => {}
        }
    }
    Prediction { top }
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

fn split_merged_bands(mask: &mut GrayImage, lines: Vec<Span>, vertical: bool) -> Vec<Span> {
    if lines.len() < 2 {
        return lines;
    }
    let mut lens: Vec<usize> = lines.iter().map(Span::len).collect();
    lens.sort_unstable();
    let median_em = if lens.len() == 2 && lens[1] >= 2 * lens[0] && lens[0] >= 8 {
        lens[0]
    } else {
        lens[lens.len() / 2]
    };
    if median_em < 8 {
        return lines;
    }
    let (w, h) = (mask.width() as usize, mask.height() as usize);
    let along_len = if vertical { h } else { w };
    let mut result = Vec::with_capacity(lines.len());
    for band in lines {
        split_one_band(mask, band, vertical, along_len, median_em, &mut result);
    }
    result
}

fn split_one_band(
    mask: &mut GrayImage,
    band: Span,
    vertical: bool,
    along_len: usize,
    median_em: usize,
    out: &mut Vec<Span>,
) {
    if band.len() * 10 < median_em * 18 {
        out.push(band);
        return;
    }
    let w = mask.width() as usize;
    let occupied = |mask: &GrayImage, along: usize, across: usize| {
        let (x, y) = if vertical {
            (across, along)
        } else {
            (along, across)
        };
        mask.as_raw()[y * w + x] >= EDGE
    };
    let row_counts: Vec<usize> = band
        .clone()
        .map(|b| (0..along_len).filter(|&a| occupied(mask, a, b)).count())
        .collect();
    let peak = row_counts.iter().copied().max().unwrap_or(0);
    if peak == 0 {
        out.push(band);
        return;
    }
    let margin = (median_em * 2 / 3).max(4);
    if band.len() <= 2 * margin {
        out.push(band);
        return;
    }
    let valleys: Vec<usize> = (margin..band.len() - margin)
        .filter(|&i| row_counts[i] * 6 <= peak)
        .map(|i| band.start + i)
        .collect();
    if valleys.is_empty() {
        out.push(band);
        return;
    }
    let half = (median_em / 2).max(2);
    let mut bridge = vec![false; along_len];
    for (a, slot) in bridge.iter_mut().enumerate() {
        if valleys.iter().any(|&vy| {
            occupied(mask, a, vy) && {
                let lo = vy.saturating_sub(half).max(band.start);
                let hi = (vy + half + 1).min(band.end);
                let filled = (lo..hi).filter(|&b| occupied(mask, a, b)).count();
                filled * 4 >= (hi - lo) * 3
            }
        }) {
            *slot = true;
        }
    }
    // Expand bridge horizontally to adjacent columns inside a tall sidebar box.
    let col_tall = |a: usize| {
        let mut first = None;
        let mut last = 0;
        for b in band.clone() {
            if occupied(mask, a, b) {
                first.get_or_insert(b);
                last = b;
            }
        }
        first.is_some_and(|s| last + 1 - s >= median_em * 3 / 2)
    };
    let mut changed = true;
    while changed {
        changed = false;
        for a in 0..along_len {
            if bridge[a] || !col_tall(a) {
                continue;
            }
            if (a > 0 && bridge[a - 1]) || (a + 1 < along_len && bridge[a + 1]) {
                bridge[a] = true;
                changed = true;
            }
        }
    }
    if !bridge.iter().any(|&b| b) {
        out.push(band);
        return;
    }
    let filtered: Vec<usize> = band
        .clone()
        .map(|b| {
            (0..along_len)
                .filter(|&a| !bridge[a] && occupied(mask, a, b))
                .count()
        })
        .collect();
    let sub: Vec<Span> = bands(&filtered)
        .into_iter()
        .map(|s| band.start + s.start..band.start + s.end)
        .collect();
    if sub.len() >= 2 && sub.iter().all(|s| s.len() >= 5) {
        for (a, &is_bridge) in bridge.iter().enumerate() {
            if !is_bridge {
                continue;
            }
            for b in band.clone() {
                let (x, y) = if vertical { (b, a) } else { (a, b) };
                mask.as_mut()[y * w + x] = 0;
            }
        }
        for s in sub {
            split_one_band(mask, s, vertical, along_len, median_em, out);
        }
    } else {
        out.push(band);
    }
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
    let mut mask = foreground(gray)?;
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
        let ch = match classify(&mask, x, y).ch() {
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
        return Ok(Reading::new(vec![classify(&mask, x, y).ch()], &[]));
    }
    let vertical = match direction {
        Direction::Auto => vertical_layout(&rows, &cols, x.len(), y.len()),
        Direction::Vertical => true,
        Direction::Horizontal => false,
    };
    let mut lines = split_merged_bands(&mut mask, if vertical { cols } else { rows }, vertical);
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
mod tests;
