use egui::{Color32, Galley, Painter, Pos2, Rect, Stroke, epaint::text::Glyph};
use flate2::read::GzDecoder;
use std::{collections::HashMap, io::Read, sync::LazyLock};
use wana_kana::{ConvertJapanese, IsJapaneseChar};

pub const SPACE: f32 = 3.;
pub const BASELINE_SPACE: f32 = 2.;
const STROKE_WIDTH: f32 = 1.2;

// A typical dictionary headword has roughly 20-point furigana. Measure
// clearance to the edge of the stroke, rather than to its centre.
pub fn ruby_horizontal_clearance(size: f32) -> f32 {
    size * (2.5 / 20.) + STROKE_WIDTH / 2.
}

fn ruby_vertical_clearance(size: f32) -> f32 {
    size * (3.5 / 20.) + STROKE_WIDTH / 2.
}

fn glyph_bounds(glyph: &Glyph) -> Rect {
    if glyph.uv_rect.is_nothing() {
        glyph.logical_rect()
    } else {
        Rect::from_min_size(glyph.pos + glyph.uv_rect.offset, glyph.uv_rect.size)
    }
}

pub fn space_ruby(
    painter: &Painter,
    galley: std::sync::Arc<Galley>,
    levels: &[bool],
    size: f32,
) -> std::sync::Arc<Galley> {
    let Some(row) = galley.rows.first() else {
        return galley;
    };
    if row.glyphs.len() != levels.len() {
        return galley;
    }
    let mut job = egui::text::LayoutJob::default();
    let format = &galley.job.sections[0].format;
    let mut start = 0;
    let mut leading = 0.;
    for (index, (byte, _)) in galley.text().char_indices().enumerate().skip(1) {
        if levels[index - 1] == levels[index] {
            continue;
        }
        let left = glyph_bounds(&row.glyphs[index - 1]);
        let right = glyph_bounds(&row.glyphs[index]);
        let extra = (2. * ruby_horizontal_clearance(size) - (right.left() - left.right())).max(0.);
        if extra > 0. {
            job.append(&galley.text()[start..byte], leading, format.clone());
            start = byte;
            leading = extra;
        }
    }
    if start == 0 {
        return galley;
    }
    job.append(&galley.text()[start..], leading, format.clone());
    job.wrap.max_width = f32::INFINITY;
    painter.layout_job(job)
}

struct Dictionary {
    words: HashMap<(String, String), usize>,
    pairs: std::collections::HashSet<(char, char)>,
    readings: HashMap<String, Option<usize>>,
}

static DICTIONARY: LazyLock<Dictionary> = LazyLock::new(|| {
    let mut text = String::new();
    GzDecoder::new(&include_bytes!("../assets/pitch-accents.tsv.gz")[..])
        .read_to_string(&mut text)
        .expect("embedded pitch accent data");
    let mut words = HashMap::new();
    let mut readings = HashMap::new();
    for line in text.lines() {
        let mut fields = line.split('\t');
        let (Some(term), Some(reading), Some(accents)) =
            (fields.next(), fields.next(), fields.next())
        else {
            continue;
        };
        let Some(accent) = accents
            .split(',')
            .next()
            .and_then(|n| n.parse::<usize>().ok())
        else {
            continue;
        };
        let reading = if reading.is_empty() { term } else { reading }.to_hiragana();
        if !reading.chars().all(|c| c.is_kana()) || accent > mora_count(&reading) {
            continue;
        }
        words
            .entry((term.to_owned(), reading.clone()))
            .or_insert(accent);
        readings
            .entry(reading)
            .and_modify(|previous| {
                if *previous != Some(accent) {
                    *previous = None;
                }
            })
            .or_insert(Some(accent));
    }
    let pairs = words
        .keys()
        .filter_map(|(term, _)| {
            let mut chars = term.chars();
            let pair = (chars.next()?, chars.next()?);
            chars.next().is_none().then_some(pair)
        })
        .collect();
    Dictionary {
        words,
        readings,
        pairs,
    }
});

pub fn known_pair(first: char, second: char) -> bool {
    DICTIONARY.pairs.contains(&(first, second))
}

fn joins_mora(c: char) -> bool {
    matches!(
        c,
        'ゃ' | 'ゅ' | 'ょ' | 'ぁ' | 'ぃ' | 'ぅ' | 'ぇ' | 'ぉ' | 'ゎ'
    )
}

pub fn mora_count(reading: &str) -> usize {
    reading
        .chars()
        .enumerate()
        .filter(|(i, c)| *i == 0 || !joins_mora(*c))
        .count()
}

pub fn accent(term: &str, reading: &str) -> Option<usize> {
    let reading = if reading.is_empty() { term } else { reading }.to_hiragana();
    if reading.is_empty() || !reading.chars().all(|c| c.is_kana()) {
        return None;
    }
    DICTIONARY
        .words
        .get(&(term.to_owned(), reading.clone()))
        .copied()
        .or_else(|| {
            (term.to_hiragana() == reading)
                .then(|| DICTIONARY.readings.get(&reading).copied().flatten())
                .flatten()
        })
}

pub fn levels(reading: &str, accent: usize) -> Vec<bool> {
    let mut mora = 0;
    reading
        .to_hiragana()
        .chars()
        .map(|c| {
            if mora == 0 || !joins_mora(c) {
                mora += 1;
            }
            if accent == 1 {
                mora == 1
            } else {
                mora > 1 && (accent == 0 || mora <= accent)
            }
        })
        .collect()
}

#[derive(Default)]
pub struct Contour {
    runs: Vec<Run>,
    ink_lines: Option<(bool, f32, f32)>,
    final_drop_length: Option<f32>,
}

struct Run {
    word: usize,
    ruby: bool,
    upper_y: f32,
    lower_y: f32,
    cell_left: f32,
    cell_right: f32,
    spans: Vec<(f32, f32, bool)>,
    final_drop: bool,
}

const HIGH: Color32 = crate::style::rgb(59, 125, 100);
const LOW: Color32 = crate::style::rgb(174, 102, 77);
const GRADIENT_HALF: f32 = 1.25;

fn color(high: bool) -> Color32 {
    if high { HIGH } else { LOW }
}

#[derive(Clone, Copy)]
struct Span {
    left: f32,
    right: f32,
    y: f32,
    high: bool,
    ruby: bool,
}

// Draw one uninterrupted line with explicit vertices at the colour stops, so
// interpolation is confined to the short transition even after tessellation.
fn colored_line(
    painter: &Painter,
    start: Pos2,
    direction: egui::Vec2,
    mut stops: Vec<(f32, Color32)>,
) {
    stops.dedup_by(|a, b| a.0 == b.0);
    let points = stops.iter().map(|(d, _)| start + direction * *d).collect();
    let stroke = egui::epaint::PathStroke::new_uv(STROKE_WIDTH, move |_, p| {
        let d = (p - start).dot(direction);
        for pair in stops.windows(2) {
            if d <= pair[1].0 {
                let t = ((d - pair[0].0) / (pair[1].0 - pair[0].0).max(f32::EPSILON)).clamp(0., 1.);
                return pair[0].1.lerp_to_gamma(pair[1].1, t);
            }
        }
        stops.last().unwrap().1
    });
    painter.add(egui::epaint::PathShape::line(points, stroke));
}

fn cap(painter: &Painter, point: Pos2, color: Color32) {
    painter.circle_filled(point, STROKE_WIDTH / 2., color);
}

fn connector(painter: &Painter, start: Pos2, end: Pos2, color: Color32, dashed: bool) {
    let length = start.distance(end);
    let direction = (end - start).normalized();
    if !dashed {
        painter.line_segment([start, end], Stroke::new(STROKE_WIDTH, color));
        return;
    }

    // Fit full dashes to the change in typographic region.
    let count = (length / 5.).round().max(2.) as usize;
    let dash = length / (count as f32 + 0.75 * (count - 1) as f32);
    for i in 0..count {
        let a = start + direction * (i as f32 * dash * 1.75);
        let b = if i + 1 == count {
            end
        } else {
            a + direction * dash
        };
        painter.line_segment([a, b], Stroke::new(STROKE_WIDTH, color));
        cap(painter, a, color);
        cap(painter, b, color);
    }
}

impl Contour {
    pub fn with_ruby_clearance(ink: Rect, size: f32) -> Self {
        let padding = ruby_vertical_clearance(size);
        Self {
            ink_lines: Some((true, ink.top() - padding, ink.bottom() + padding)),
            ..Self::default()
        }
    }

    pub fn with_kana_clearance(ink: Rect, size: f32) -> Self {
        let padding = ruby_vertical_clearance(size * 0.43);
        Self {
            ink_lines: Some((false, ink.top() - padding, ink.bottom() + padding)),
            final_drop_length: Some(size * 0.15),
            ..Self::default()
        }
    }

    pub fn add(
        &mut self,
        (word, ruby): (usize, bool),
        galley: &Galley,
        origin: Pos2,
        start: usize,
        levels: &[bool],
        cell: std::ops::Range<f32>,
    ) {
        let Some(row) = galley.rows.first() else {
            return;
        };
        let Some(glyphs) = row.glyphs.get(start..start + levels.len()) else {
            return;
        };
        if glyphs.is_empty() {
            return;
        }
        let ink_lines = self.ink_lines.filter(|(is_ruby, _, _)| *is_ruby == ruby);
        let (upper_y, lower_y) = if let Some((_, upper, lower)) = ink_lines {
            (upper, lower)
        } else {
            (
                origin.y - SPACE / 2.,
                origin.y + galley.size().y + SPACE / 2.,
            )
        };
        if self
            .runs
            .last()
            .is_none_or(|run| run.word != word || run.ruby != ruby)
        {
            self.runs.push(Run {
                word,
                ruby,
                upper_y,
                lower_y,
                cell_left: cell.start,
                cell_right: cell.end,
                spans: Vec::new(),
                final_drop: false,
            });
        }
        let run = self.runs.last_mut().unwrap();
        run.cell_right = cell.end;
        for (glyph, &level) in glyphs.iter().zip(levels) {
            let bounds = if ink_lines.is_some() {
                glyph_bounds(glyph)
            } else {
                glyph.logical_rect()
            };
            run.spans.push((
                origin.x + row.pos.x + bounds.left(),
                origin.x + row.pos.x + bounds.right(),
                level,
            ));
        }
    }

    pub fn mark_final_drop(&mut self) {
        if let Some(run) = self.runs.last_mut() {
            run.final_drop = true;
        }
    }

    pub fn paint(&self, painter: &Painter, origin: Pos2) {
        for runs in self.runs.chunk_by(|a, b| a.word == b.word) {
            let mut spans: Vec<Span> = Vec::new();
            for (index, run) in runs.iter().enumerate() {
                let previous = index.checked_sub(1).and_then(|i| runs.get(i));
                let next = runs.get(index + 1);
                // The lower ruby line and upper kana line can meet in the
                // gap between the two text sizes. Keep the kana's upper
                // line aligned with the ruby's lower line at either edge.
                let touching_ruby = if run.ruby {
                    None
                } else {
                    previous.filter(|r| r.ruby).or_else(|| next.filter(|r| r.ruby))
                };
                let upper_y = touching_ruby.map_or(run.upper_y, |r| r.lower_y);
                for (i, &(left, right, high)) in run.spans.iter().enumerate() {
                    let left = if i == 0 {
                        previous.map_or(run.cell_left + 1., |r| (r.cell_right + run.cell_left) / 2.)
                    } else {
                        (run.spans[i - 1].1 + left) / 2.
                    };
                    let right = if i + 1 == run.spans.len() {
                        next.map_or(run.cell_right - 1., |r| (run.cell_right + r.cell_left) / 2.)
                    } else {
                        (right + run.spans[i + 1].0) / 2.
                    };
                    let y = if high { upper_y } else { run.lower_y };
                    if let Some(last) = spans.last_mut()
                        && last.y == y
                        && last.high == high
                        && last.ruby == run.ruby
                    {
                        last.right = right;
                    } else {
                        spans.push(Span {
                            left,
                            right,
                            y,
                            high,
                            ruby: run.ruby,
                        });
                    }
                }
            }

            let mut i = 0;
            while i < spans.len() {
                let start = i;
                let y = spans[i].y;
                while i + 1 < spans.len() && spans[i + 1].y == y {
                    i += 1;
                }
                let group = &spans[start..=i];
                let left = group[0].left;
                let right = group.last().unwrap().right;
                let next = spans.get(i + 1).copied();
                let final_drop =
                    next.is_none() && runs.last().unwrap().final_drop && group.last().unwrap().high;
                let mut stops = Vec::new();
                for (j, span) in group.iter().enumerate() {
                    let before = (start + j)
                        .checked_sub(1)
                        .map(|k| spans[k])
                        .filter(|s| s.y == y);
                    let after = spans.get(start + j + 1);
                    let c = color(span.high);
                    let half = GRADIENT_HALF.min((span.right - span.left).max(0.) / 2.);
                    let begin = before.map_or(c, |s| color(s.high).lerp_to_gamma(c, 0.5));
                    let end = after.map_or(c, |s| {
                        if s.y == y {
                            c.lerp_to_gamma(color(s.high), 0.5)
                        } else {
                            color(s.high)
                        }
                    });
                    if j == 0 {
                        stops.push((span.left - left, begin));
                    }
                    if begin != c {
                        stops.push((span.left - left + half, c));
                    }
                    if end != c {
                        if after.is_some_and(|s| s.y != y) {
                            // Switch pitch just before the vertical section, as
                            // in the mockup. The connector has the new colour.
                            let width = (span.right - span.left).max(0.);
                            let transition = 2.5_f32.min(width / 4.);
                            let gradient = GRADIENT_HALF.min(transition);
                            stops.push((span.right - left - transition - gradient, c));
                            stops.push((span.right - left - transition + gradient, end));
                        } else {
                            stops.push((span.right - left - half, c));
                        }
                    }
                    if final_drop && j + 1 == group.len() {
                        stops.push((span.right - left - half, c));
                        stops.push((span.right - left, c.lerp_to_gamma(LOW, 0.5)));
                    } else {
                        stops.push((span.right - left, end));
                    }
                }
                let a = origin + egui::vec2(left, y);
                let b = origin + egui::vec2(right, y);
                cap(painter, a, stops[0].1);
                cap(painter, b, stops.last().unwrap().1);
                colored_line(painter, a, egui::Vec2::X, stops);
                if let Some(next) = next {
                    connector(
                        painter,
                        b,
                        origin + egui::vec2(right, next.y),
                        color(next.high),
                        group.last().unwrap().ruby != next.ruby,
                    );
                } else if final_drop {
                    // Retain the word-final drop cue for accented final morae.
                    let run = runs.last().unwrap();
                    let length = if run.ruby {
                        run.lower_y - y
                    } else {
                        self.final_drop_length.unwrap_or(3.)
                    }
                    .max(GRADIENT_HALF);
                    colored_line(
                        painter,
                        b,
                        egui::Vec2::Y,
                        vec![
                            (0., HIGH.lerp_to_gamma(LOW, 0.5)),
                            (GRADIENT_HALF, LOW),
                            (length, LOW),
                        ],
                    );
                    cap(painter, b + egui::vec2(0., length), LOW);
                }
                i += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn dictionary_and_mora_levels() {
        assert_eq!(accent("食べる", "たべる"), Some(2));
        assert_eq!(accent("猫", "ねこ"), Some(1));
        assert_eq!(levels("きょう", 1), vec![true, true, false]);
        assert_eq!(levels("けってい", 0), vec![false, true, true, true]);
        assert_eq!(
            levels("ありがとう", accent("有難う", "ありがとう").unwrap()),
            vec![false, true, false, false, false]
        );
        assert_eq!(
            levels("たべる", accent("食べる", "たべる").unwrap()),
            vec![false, true, false]
        );
        assert_eq!(
            levels("こもれび", accent("木漏れ日", "こもれび").unwrap()),
            vec![false, true, true, false]
        );
        assert_eq!(accent("猫", "いぬ"), None);
    }
}
