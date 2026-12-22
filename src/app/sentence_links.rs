use super::*;
use egui::{FontId, Galley};
use std::{collections::HashMap, ops::Range, sync::mpsc};

struct SentenceWord {
    range: Range<usize>,
    word: Word,
    ruby: Vec<(Range<usize>, String)>,
}

type Words = Vec<SentenceWord>;

const RUBY_SIZE: f32 = 13.;

fn sentence_ruby(surface: &str, word: &Word) -> Vec<(Range<usize>, String)> {
    use crate::conjugation::{self, advanced};
    use wana_kana::IsJapaneseChar;

    if !surface.chars().any(|ch| ch.is_kanji() || ch == '々') {
        return Vec::new();
    }
    let reading = if surface == word.term {
        Some(word.reading.clone())
    } else {
        let classes = word.classes(&word.term);
        let reading_classes = classes & word.classes(&word.reading);
        let readings = conjugation::forms(&word.reading, reading_classes);
        let basic = conjugation::forms(&word.term, classes)
            .iter()
            .find_map(|form| {
                let index = form
                    .variants
                    .iter()
                    .position(|variant| variant == surface)?;
                let read = readings.iter().find(|read| read.label == form.label)?;
                read.variants.get(index).cloned()
            });
        basic.or_else(|| {
            let forms = advanced::forms(&word.term, classes, word.transitive());
            let form = forms.iter().find(|form| form.spelling == surface)?;
            advanced::forms(&word.reading, reading_classes, word.transitive())
                .into_iter()
                .find(|read| read.number == form.number)
                .map(|read| read.spelling)
        })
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
            let ruby = sentence_ruby(&surface, &word)
                .into_iter()
                .map(|(part, reading)| (range.start + part.start..range.start + part.end, reading))
                .collect();
            SentenceWord { range, word, ruby }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn ruby_layout_reserves_collision_free_space_and_compact_height() {
        let ctx = Context::default();
        let mut links = SentenceLinks::default();
        let sentence = "月の光が湖を照らしていた。";
        if !crate::reference::available() {
            return;
        }
        links.cache.insert(sentence.into(), lookup(sentence));
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let _ = setup(ui.ctx());
        });
        let _ = ctx.run_ui(egui::RawInput::default(), |ui| {
            let layout = links.layout(ui, sentence, font(18.), 600.);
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
            let wrapped = links.layout(ui, sentence, font(18.), 95.);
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
        });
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
        job.append(part.text, trailing + part.padding, format.clone());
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

impl SentenceLinks {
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
    ) -> SentenceLayout {
        self.poll();
        use wana_kana::IsJapaneseChar;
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
        SentenceLayout {
            sentence: sentence.to_owned(),
            rows,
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
        let sentence = &layout.sentence;
        let Some(words) = self.cache.get(sentence) else {
            let bounds = Rect::from_min_size(origin, layout.size).intersect(clip);
            let response = ui.interact(bounds, id, egui::Sense::hover());
            if ui.is_rect_visible(bounds) && crate::reference::available() {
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
                response.on_hover_ui(|ui| {
                    ui.set_max_width(320.);
                    ui.label(egui::RichText::new(&word.term).font(jp(22.)).color(INK));
                    if word.reading != word.term && !word.reading.is_empty() {
                        ui.label(
                            egui::RichText::new(&word.reading)
                                .font(jp(15.))
                                .color(MUTED),
                        );
                    }
                    if !word.kind.is_empty() {
                        ui.label(egui::RichText::new(&word.kind).color(GREEN));
                    }
                    for meaning in word.meanings.iter().take(3) {
                        ui.label(meaning);
                    }
                    ui.label(
                        egui::RichText::new("Click to open word page")
                            .small()
                            .color(MUTED),
                    );
                });
            }
        }
        selected
    }
}
