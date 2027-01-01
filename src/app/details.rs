use super::*;
use crate::conjugation::advanced::Section;
use crate::kanji::Kanji;
use crate::reference::Details;
use crate::tatoeba;
use egui::FontId;

pub(super) struct WordPage {
    pub id: u64,
    details: Details,
    selected: usize,
    loaded: usize,
    related: Vec<Word>,
    conjugation_variety: Option<Section>,
    conjugation_group: i32,
    conjugation_query: String,
    conjugation_rows: Option<ConjugationRows>,
    sentences: Vec<tatoeba::Sentence>,
    sentence_next: Option<String>,
    sentence_pending: Option<tatoeba::Pending>,
    sentence_error: bool,
}

impl App {
    pub(super) fn pin_example(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        word: &Word,
        ja: &str,
        make: impl FnOnce() -> Option<crate::sentences::Example>,
    ) {
        if !ui.is_rect_visible(r) {
            ui.skip_ahead_auto_ids(1);
            return;
        }
        let index = self
            .library
            .sentences
            .iter()
            .position(|s| s.example.ja == ja);
        let response = hit(ui, r);
        let (symbol, color, hint) = if index.is_some() {
            (Icon::Check, GREEN, "Unpin from sentence practice")
        } else {
            (Icon::Plus, MUTED, "Pin for offline sentence practice")
        };
        icon(
            ui,
            symbol,
            r.center(),
            18.,
            hover_color(&response, color, RED),
        );
        if response.on_hover_text(hint).clicked() {
            if let Some(index) = index {
                self.library.sentences.remove(index);
                self.notify("Sentence unpinned");
            } else if let Some(example) = make().filter(|e| e.valid()) {
                let mut pinned = crate::sentences::Pinned::new(word, example);
                pinned.readings = self.sentence_links.overrides_for(&pinned.example.ja);
                self.library.sentences.push(pinned);
                self.sentence_tab = true;
                self.notify("Pinned to Dashboard · Sentences");
            } else {
                self.notify("Practice requires a translated sentence of up to 120 characters.");
                return;
            }
            self.save();
        }
    }
    pub(super) fn conjugation_dialog(
        &mut self,
        ctx: &Context,
        progress: f32,
    ) -> Option<egui::LayerId> {
        let state = self.trail.last_mut()?;
        let max_size = (ctx.content_rect().size() - vec2(92., 92.)).max(vec2(220., 200.));
        let min_size = vec2(360., 310.).min(max_size);
        let id = Id::unique(("conjugations", state.id));
        let frame = Frame::new().fill(WHITE).inner_margin(22).corner_radius(16);
        let modal = dialogs::animated_modal(ctx, id, frame, progress, |ui| {
            egui::Resize::default()
                .id(Id::unique(("conjugation dialog size", state.id)))
                .default_size(vec2(640., 590.).min(max_size))
                .min_size(min_size)
                .max_size(max_size)
                .with_stroke(false)
                .show(ui, |ui| conjugation_dialog_body(ui, state))
        });
        if !modal.inner && !modal.should_close() {
            self.dialog = Some(Dialog::Conjugations);
        }
        Some(modal.response.layer_id)
    }

    pub(super) fn show_word(&mut self, word: Word) {
        let details = Details::new(word);
        let sentence_next = Some(tatoeba::search_url(&details.word.term));
        let related = details
            .kanji
            .first()
            .map(|(_, k)| k.related(&details.word.term))
            .unwrap_or_default();
        self.next_detail_id += 1;
        self.trail.push(WordPage {
            id: self.next_detail_id,
            details,
            selected: 0,
            loaded: 0,
            related,
            conjugation_variety: None,
            conjugation_group: 0,
            conjugation_query: String::new(),
            conjugation_rows: None,
            sentences: Vec::new(),
            sentence_next,
            sentence_pending: None,
            sentence_error: false,
        });
    }

    pub(super) fn sentences_dialog(
        &mut self,
        ctx: &Context,
        progress: f32,
        copy: Option<Dialog>,
    ) -> Option<egui::LayerId> {
        let mut state = self.trail.pop()?;
        if let Some(pending) = &state.sentence_pending {
            match pending.try_recv() {
                Ok(Ok(page)) => {
                    state.sentence_pending = None;
                    state.sentence_next = page.paging.next;
                    for sentence in page.data {
                        if sentence
                            .translations
                            .iter()
                            .any(|t| t.lang.as_deref() == Some("eng"))
                            && !state.sentences.iter().any(|s| s.id == sentence.id)
                            && !state.details.entry.senses.iter().any(|sense| {
                                sense.examples.iter().any(|[ja, _, _]| ja == &sentence.text)
                            })
                        {
                            state.sentences.push(sentence);
                        }
                    }
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
                _ => {
                    state.sentence_pending = None;
                    state.sentence_error = true;
                }
            }
        }
        let mut next = None;
        let id = Id::unique(("sentences", state.id));
        let frame = Frame::new().fill(WHITE).inner_margin(22).corner_radius(16);
        let duration = if self.library.animations && ctx.content_rect().width() >= 1228. {
            0.5
        } else {
            0.
        };
        let slide = ctx.animate_bool_with_time_and_easing(
            id.with("copy slide"),
            copy.is_some(),
            duration,
            egui::emath::easing::cubic_out,
        );
        let mut dismiss_copy = false;
        if slide == 0. || duration == 0. {
            self.closing_sentence_copy = None;
        }
        let closing = self.closing_sentence_copy.take();
        // Shift by half the width of the copy panel and gap.
        let modal = dialogs::offset_modal(ctx, id, Frame::NONE, progress, -248. * slide, |ui| {
            let panel = frame.show(ui, |ui| {
                if copy.is_some() || closing.is_some() {
                    let opacity = ui.opacity();
                    ui.disable();
                    ui.set_opacity(egui::lerp(opacity..=ui.opacity(), slide));
                }
                ui.set_width((ctx.content_rect().width() - 92.).clamp(220., 640.));
                ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
                let head = row(ui, 37.);
                fit(
                    ui,
                    rect(head.min, head.width() - 48., 37.),
                    &format!("Example sentences · {}", state.details.word.term),
                    bold(23.),
                    INK,
                );
                let close = button(
                    ui,
                    rect(head.right_top() - vec2(36., 0.), 36., 36.),
                    "",
                    Some(Icon::Close),
                    Plain,
                );
                ui.add_space(8.);
                para(
                    ui,
                    "Japanese with English translations · Tatoeba",
                    font(15.),
                    MUTED,
                );
                ui.add_space(12.);
                ScrollArea::vertical()
                        .auto_shrink([false, false])
                        .max_height((ctx.content_rect().height() - 215.).clamp(100., 480.))
                        .show(ui, |ui| {
                            for sentence in &state.sentences {
                                card(ui, |ui| {
                                    let en = sentence.translations.iter().find(|t| t.lang.as_deref() == Some("eng")).unwrap();
                                    let galley = self.sentence_links.layout(ui, &sentence.text, jp(19.),
                                        (ui.available_width() - 96.).max(1.), Some(&state.details.word));
                                    let area = row(ui, galley.size.y.max(29.));
                                    let sentence_area = rect(area.min, (area.width() - 96.).max(1.), area.height());
                                    if let Some(word) = self.sentence_links.paint(ui, area.min, &galley, sentence_area) {
                                        next = Some(word);
                                    }
                                    let action_y = (galley.first_base_center() - 14.5).max(0.);
                                    self.pin_example(ui,rect(area.right_top()-vec2(92.,-action_y),28.,29.),&state.details.word,&sentence.text,
                                        || crate::sentences::Example::online(sentence));
                                    self.sentence_speaker(ui, rect(area.right_top() - vec2(60., -action_y), 28., 29.), &sentence.text);
                                    if button(ui, rect(area.right_top() - vec2(29., -action_y), 29., 29.), "", Some(self.copy_icon("sentence", &sentence.text)), Plain) {
                                        let opened_at = self.dialog_opened_at;
                                        self.copy_sentence_dialog(&sentence.text, &en.text);
                                        if ctx.content_rect().width() >= 1228. {
                                            self.dialog_opened_at = opened_at;
                                        }
                                        if let Some(Dialog::CopyText { return_to_sentences, .. }) = &mut self.dialog {
                                            *return_to_sentences = true;
                                        }
                                    }
                                    ui.add_space(5.);
                                    para(ui, &en.text, font(16.), MUTED);
                                    ui.add_space(8.);
                                    para(ui, &sentence.credit(), font(12.), MUTED);
                                    para(ui, &en.credit(), font(12.), MUTED);
                                });
                            }
                            if state.sentence_pending.is_some() {
                                para(ui, "Loading sentences…", font(16.), MUTED);
                            } else if state.sentence_error {
                                para(ui, "Could not load sentences from Tatoeba. Check your connection and try again.", font(16.), MUTED);
                            } else if state.sentences.is_empty() {
                                para(ui, "No additional sentences found.", font(16.), MUTED);
                            }
                            if state.sentence_pending.is_none() && let Some(url) = &state.sentence_next {
                                ui.add_space(10.);
                                let area = row(ui, 42.);
                                if button(ui, area, if state.sentence_error { "Try again" } else { "Load more sentences" }, None, Outline) {
                                    state.sentence_error = false;
                                    state.sentence_pending = Some(tatoeba::fetch(url.clone(), ctx.clone()));
                                }
                            }
                        });
                close
            });
            if let Some(dialog @ Dialog::CopyText { sentence, translation, romaji, .. }) = copy.as_ref().or(closing.as_ref()) {
                let bounds = panel.response.rect;
                let rows = [sentence, translation, romaji].into_iter()
                    .filter(|value| !value.trim().is_empty()).count();
                let height = 162. + 50. * rows as f32;
                let origin = bounds.right_center() + vec2(24., -height / 2.);
                let mut side = ui.new_child(UiBuilder::new()
                    .id_salt("sentence copy")
                    .sense(egui::Sense::CLICK | egui::Sense::DRAG)
                    .max_rect(rect(origin, 472., height)));
                if closing.is_some() {
                    side.disable();
                }
                side.set_opacity(ui.opacity() * slide);
                dismiss_copy = Frame::new().fill(WHITE).inner_margin(26).corner_radius(16)
                    .show(&mut side, |ui| self.dialog_body(ui, dialog, "Copy sentence")).inner;
            }
            panel.inner
        });
        self.trail.push(state);
        self.closing_sentence_copy = closing;
        if let Some(dialog) = copy {
            self.dialog = Some(if dismiss_copy || modal.should_close() {
                self.closing_sentence_copy = Some(dialog);
                ctx.request_repaint();
                Dialog::Sentences
            } else {
                dialog
            });
            return Some(modal.response.layer_id);
        }
        if let Some(word) = next {
            self.show_word(word);
            ctx.request_repaint();
        } else if !modal.inner && !modal.should_close() && self.dialog.is_none() {
            self.dialog = Some(Dialog::Sentences);
        }
        Some(modal.response.layer_id)
    }
    pub(super) fn word_navigation(&mut self, ui: &mut Ui, margin: f32) -> bool {
        let state = self.trail.pop().expect("word page");
        let word = &state.details.word;
        let top = row(ui, 74.).shrink2(vec2(margin, 0.));
        let back = if let Some(parent) = self.trail.last() {
            format!("Back to {}", parent.details.word.term)
        } else {
            match self.page {
                Page::List(_) => "Back to list".into(),
                Page::Quiz => "Back to quiz".into(),
                Page::Dictionary if !self.searched.is_empty() => "Back to results".into(),
                _ => "Back to dictionary".into(),
            }
        };
        let area = rect(top.left_center() - vec2(0., 19.), 220., 38.);
        let res = hit(ui, area);
        let color = hover_color(&res, MUTED, RED);
        icon(
            ui,
            Icon::Back,
            area.left_center() + vec2(10., 0.),
            19.,
            color,
        );
        fit(
            ui,
            rect(area.min + vec2(27., 0.), 190., 38.),
            &back,
            bold(15.),
            color,
        );
        if res.clicked()
            || (self.dialog.is_none()
                && ui.input(|i| {
                    i.key_pressed(Key::Escape) || i.modifiers.alt && i.key_pressed(Key::ArrowLeft)
                }))
        {
            ui.ctx().request_repaint();
            return true;
        }
        let is_active = self.pronunciation.as_ref().is_some_and(|pending| {
            matches!(&pending.utterance, audio::Utterance::Word { term, .. } if term == &word.term)
        });
        let audio_label = match self.pronunciation.as_ref().filter(|pending| {
            matches!(&pending.utterance, audio::Utterance::Word { term, .. } if term == &word.term)
        }) {
            Some(pending) if pending.is_playing() => "Stop",
            Some(_) => "Cancel",
            None => "Pronunciation",
        };
        if button(
            ui,
            rect(top.right_center() - vec2(443., 19.), 171., 38.),
            audio_label,
            Some(Icon::Speaker),
            Outline,
        ) {
            if is_active {
                self.stop_audio();
            } else {
                let reading = if word.reading.is_empty() {
                    state
                        .details
                        .entry
                        .forms
                        .iter()
                        .find(|pair| pair[0] == word.term)
                        .map_or("", |pair| pair[1].as_str())
                } else {
                    &word.reading
                };
                self.play_audio(
                    ui.ctx(),
                    audio::Utterance::Word {
                        term: word.term.clone(),
                        reading: reading.to_owned(),
                    },
                );
            }
        }
        if button(
            ui,
            rect(top.right_center() - vec2(267., 19.), 130., 38.),
            "Copy word",
            Some(self.copy_icon("word", &word.term)),
            Plain,
        ) {
            let reading = state.details.entry.forms.iter()
                .find(|pair| pair[0] == word.term && word.reading.is_empty())
                .map_or(word.reading.as_str(), |pair| pair[1].as_str());
            self.copy_word_dialog(&word.term, reading);
        }
        self.add_button(ui, top.right_center() - vec2(125., 19.), word);
        self.trail.push(state);
        false
    }
    pub(super) fn word_page(&mut self, ui: &mut Ui) {
        let mut state = self.trail.pop().expect("word page");
        let d = &state.details;
        let word = &d.word;
        let summary = row(ui, 135.);
        let image_width = (summary.width() * 0.48).min(419.);
        let cut = summary.right() - image_width;
        let left = Rect::from_min_max(summary.min, pos2(cut + 1., summary.bottom()));
        let right = rect(pos2(cut, summary.top()), image_width, summary.height());
        let art = self.artwork(ui.ctx());
        egui::Image::new(art)
            .uv(Rect::from_min_max(pos2(0.16, 0.), pos2(0., 1.)))
            .corner_radius(egui::CornerRadius {
                nw: 14,
                sw: 14,
                ne: 0,
                se: 0,
            })
            .paint_at(ui, left);
        egui::Image::new(art)
            .corner_radius(egui::CornerRadius {
                nw: 0,
                sw: 0,
                ne: 14,
                se: 14,
            })
            .paint_at(ui, right);
        let p = summary.min + vec2(25., 0.);
        let available = cut - p.x + image_width * 0.12;
        let kana = if word.reading.is_empty() {
            d.entry
                .forms
                .iter()
                .find(|pair| pair[0] == word.term)
                .map_or("", |pair| pair[1].as_str())
        } else {
            word.reading.as_str()
        };
        let term_bounds = furigana(
            ui,
            rect(p + vec2(0., 8.), available, 116.),
            &word.term,
            kana,
            47.,
            INK,
            FuriganaLayout::Headword,
        );
        let mut x = term_bounds.right() + 18.;
        let frequency = crate::dictionary::frequency_rank(&word.term)
            .map(|rank| format!("Freq #{rank}"))
            .unwrap_or_default();
        for (label, bg, fg) in [
            (
                if d.entry.common || word.common {
                    "Common"
                } else {
                    ""
                },
                rgb(227, 243, 235),
                GREEN,
            ),
            (word.jlpt.as_str(), rgb(229, 237, 249), rgb(53, 87, 137)),
            (frequency.as_str(), rgb(250, 239, 213), rgb(128, 86, 20)),
        ] {
            if label.is_empty() {
                continue;
            }
            let w = ui
                .painter()
                .layout_no_wrap(label.into(), bold(14.), fg)
                .size()
                .x
                + 28.;
            if x + w > p.x + available {
                break;
            }
            let badge = rect(pos2(x, p.y + 33.), w, 29.);
            ui.painter().rect_filled(badge, 7, bg);
            center(ui, badge.center(), label, bold(14.), fg);
            if label == frequency {
                ui.interact(badge, ui.scope_id().with("frequency"), egui::Sense::hover())
                    .on_hover_text("Japanese subtitles · OpenSubtitles 2016 via FrequencyWords\nLower ranks mean more frequent spellings. Readings are grouped.");
            }
            x += w + 8.;
        }
        ui.add_space(22.);
        let kana_tiles = stroke_kana(&word.term, kana);
        if !kana_tiles.is_empty() {
            let per_row = ((ui.available_width() - 118.) / 48.).floor().max(1.) as usize;
            for (line, tiles) in kana_tiles.chunks(per_row).enumerate() {
                let strip = row(ui, 48.);
                if line == 0 {
                    text(ui, strip.left_center(), "Kana strokes", bold(15.), INK);
                }
                for (index, &ch) in tiles.iter().enumerate() {
                    let tile = rect(strip.min + vec2(118. + index as f32 * 48., 2.), 44., 44.);
                    if button(ui, tile, &ch.to_string(), None, Outline) {
                        self.open_strokes(ch);
                    }
                }
            }
            ui.add_space(16.);
        }
        if let Some(found) = &word.inflection {
            inflection_breakdown(ui, found);
            ui.add_space(14.);
        }
        if !d.conjugation.is_empty() || !d.advanced_conjugation.is_empty() {
            let action = row(ui, 42.);
            if button(
                ui,
                rect(action.min, 205., action.height()),
                "View conjugations",
                Some(Icon::Pen),
                Outline,
            ) {
                self.open(Dialog::Conjugations);
            }
            ui.add_space(20.);
        }
        let mut next = None;
        let mut copied = None;
        let start = ui.next_widget_position();
        let w = ui.available_width();
        let gap = if w > 860. { 26. } else { 16. };
        let right_width = (w * 0.36).max(282.);
        let split = !d.kanji.is_empty();
        let main_width = if split { w - gap - right_width } else { w };
        let col = |p, width| {
            UiBuilder::new()
                .max_rect(rect(p, width, 100.))
                .layout(egui::Layout::top_down(egui::Align::Min))
        };
        let mut main = ui.new_child(col(start, main_width));
        main.set_width(main_width);
        heading(&mut main, Icon::Book, "Meanings & examples");
        if !crate::reference::available() {
            para(
                &mut main,
                "Add reference.bin for additional examples, spellings and related words.",
                font(15.),
                MUTED,
            );
            main.add_space(8.);
        }
        let meanings = &d.entry.senses;
        let extra = word
            .meanings
            .iter()
            .filter(|m| !meanings.iter().any(|s| s.meaning.eq_ignore_ascii_case(m)))
            .cloned()
            .collect::<Vec<_>>();
        if !extra.is_empty()
            && (matches!(self.page, Page::List(_))
                || !self.searched.is_empty()
                || !self.trail.is_empty())
        {
            let definition = extra.join(" · ");
            card(&mut main, |ui| {
                let bar = row(ui, 25.);
                fit(
                    ui,
                    rect(bar.min, (bar.width() - 36.).max(1.), 25.),
                    if matches!(self.page, Page::List(_)) && self.trail.is_empty() {
                        "List definition"
                    } else {
                        "Quick definition"
                    },
                    bold(14.),
                    GREEN,
                );
                let copy = rect(pos2(bar.right() - 29., bar.top() - 2.), 29., 29.);
                let response = hit(ui, copy);
                icon(
                    ui,
                    self.copy_icon("definition", &definition),
                    copy.center(),
                    16.,
                    hover_color(&response, MUTED, RED),
                );
                if response.on_hover_text("Copy definition").clicked() {
                    ui.ctx().copy_text(definition.clone());
                    self.mark_copied(ui.ctx(), "definition", &definition);
                    copied = Some("Definition copied");
                }
                ui.add_space(4.);
                para(ui, &definition, font(17.), INK);
            });
        }
        for (i, sense) in meanings.iter().enumerate() {
            card(&mut main, |ui| {
                let label = sense.kind();
                let kind = if label.is_empty() {
                    if word.kind.is_empty() {
                        "Meaning"
                    } else {
                        &word.kind
                    }
                } else {
                    &label
                };
                let bar = row(ui, 25.);
                let copy = rect(pos2(bar.right() - 29., bar.top() - 2.), 29., 29.);
                let copy_response = hit(ui, copy);
                icon(
                    ui,
                    self.copy_icon("definition", &sense.meaning),
                    copy.center(),
                    16.,
                    hover_color(&copy_response, MUTED, RED),
                );
                if copy_response.on_hover_text("Copy definition").clicked() {
                    let mut definition = sense.meaning.clone();
                    if !sense.notes.is_empty() {
                        definition.push('\n');
                        definition.push_str(&sense.notes.join(" · "));
                    }
                    ui.ctx().copy_text(definition);
                    self.mark_copied(ui.ctx(), "definition", &sense.meaning);
                    copied = Some("Definition copied");
                }
                let badge = rect(bar.min, 26., 25.);
                ui.painter().rect_filled(badge, 7, PALE);
                center(ui, badge.center(), &(i + 1).to_string(), bold(14.), RED);
                fit(
                    ui,
                    rect(bar.min + vec2(36., 0.), (bar.width() - 72.).max(1.), 25.),
                    kind,
                    bold(15.),
                    GREEN,
                );
                ui.add_space(9.);
                para(ui, &sense.meaning, font(18.), INK);
                if !sense.notes.is_empty() {
                    ui.add_space(5.);
                    para(ui, &sense.notes.join(" · "), font(14.), MUTED);
                }
                for [ja, en, id] in &sense.examples {
                    ui.add_space(10.);
                    let start = ui.next_widget_position();
                    Frame::new()
                        .inner_margin(egui::Margin {
                            left: 15,
                            right: 62,
                            top: 0,
                            bottom: 0,
                        })
                        .show(ui, |ui| {
                            let galley = self.sentence_links.layout(
                                ui,
                                ja,
                                font(18.),
                                (ui.available_width() - 34.).max(1.),
                                Some(word),
                            );
                            let r = row(ui, galley.size.y.max(25.));
                            let action_y = (galley.first_base_center() - 12.5).max(0.);
                            let speaker =
                                rect(r.min + vec2(galley.size.x + 5., action_y), 28., 25.);
                            let sentence_area = rect(r.min, (r.width() - 34.).max(1.), r.height());
                            if let Some(word) =
                                self.sentence_links.paint(ui, r.min, &galley, sentence_area)
                            {
                                next = Some(word);
                            }
                            self.sentence_speaker(ui, speaker, ja);
                            ui.add_space(2.);
                            para(ui, en, font(15.5), MUTED);
                        });
                    let end = ui.next_widget_position();
                    ui.painter().rect_filled(
                        rect(start, 3., end.y - start.y),
                        2,
                        rgb(238, 177, 151),
                    );
                    let copy = rect(
                        pos2(start.x + ui.available_width() - 29., start.y),
                        29.,
                        29.,
                    );
                    let resp = hit(ui, copy);
                    self.pin_example(ui, copy.translate(vec2(-30., 0.)), word, ja, || {
                        Some(crate::sentences::Example::local(ja, en, id))
                    });
                    icon(
                        ui,
                        self.copy_icon("sentence", ja),
                        copy.center(),
                        16.,
                        hover_color(&resp, MUTED, RED),
                    );
                    if resp.clicked() {
                        self.copy_sentence_dialog(ja, en);
                    }
                    resp.on_hover_text(if id.is_empty() {
                        "Copy sentence".to_owned()
                    } else {
                        format!("Copy sentence\nTatoeba {id}")
                    });
                }
            });
        }
        let action = row(&mut main, 42.);
        if button(
            &mut main,
            rect(action.min, action.width().min(230.), 42.),
            "View more sentences",
            Some(Icon::Book),
            Outline,
        ) {
            if state.sentences.is_empty()
                && state.sentence_pending.is_none()
                && !state.sentence_error
                && let Some(url) = &state.sentence_next
            {
                state.sentence_pending = Some(tatoeba::fetch(url.clone(), ui.ctx().clone()));
            }
            self.open(Dialog::Sentences);
        }
        main.add_space(20.);
        let alternatives = d
            .entry
            .forms
            .iter()
            .filter(|[t, r]| t != &word.term || r != kana)
            .collect::<Vec<_>>();
        if !alternatives.is_empty() {
            heading(&mut main, Icon::Lists, "Other forms");
            card(&mut main, |ui| {
                for [t, r] in alternatives {
                    let row = row(ui, 73.);
                    if !ui.is_rect_visible(row) {
                        ui.skip_ahead_auto_ids(1);
                        continue;
                    }
                    let res = hit(ui, row);
                    furigana(
                        ui,
                        rect(row.min, row.width() - 30., 73.),
                        t,
                        r,
                        22.,
                        hover_color(&res, INK, RED),
                        FuriganaLayout::Headword,
                    );
                    icon(
                        ui,
                        Icon::Next,
                        row.right_center() - vec2(9., 0.),
                        15.,
                        MUTED,
                    );
                    if res.clicked() {
                        next = d.entry.as_word(t, r);
                    }
                }
            });
        }
        let mut height = main.min_rect().height();
        if split {
            let mut side = ui.new_child(col(start + vec2(main_width + gap, 0.), right_width));
            side.set_width(right_width);
            if !d.kanji.is_empty() {
                heading(&mut side, Icon::Lists, "Kanji breakdown");
                card(&mut side, |ui| {
                    if d.kanji.len() > 1 {
                        let per_row = (ui.available_width() / 53.).floor().max(1.) as usize;
                        for (line, chunk) in d.kanji.chunks(per_row).enumerate() {
                            let r = row(ui, 55.);
                            for (n, (ch, _)) in chunk.iter().enumerate() {
                                let idx = line * per_row + n;
                                let tab = rect(r.min + vec2(53. * n as f32, 0.), 45., 45.);
                                let resp = hit(ui, tab);
                                if resp.clicked() {
                                    state.selected = idx;
                                }
                                let active = idx == state.selected;
                                ui.painter().rect(
                                    tab,
                                    8,
                                    if active { PALE } else { BG },
                                    Stroke::new(
                                        1.,
                                        hover_color(&resp, if active { RED } else { LINE }, RED),
                                    ),
                                    StrokeKind::Inside,
                                );
                                center(
                                    ui,
                                    tab.center(),
                                    &ch.to_string(),
                                    jp(24.),
                                    if active { RED } else { INK },
                                );
                            }
                        }
                    }
                    let (ch, k) = &d.kanji[state.selected];
                    kanji_panel(ui, *ch, k);
                    ui.add_space(6.);
                    let area = row(ui, 36.);
                    self.stroke_button(ui, area, *ch);
                });
            }
            if let Some((ch, k)) = d.kanji.get(state.selected) {
                if state.selected != state.loaded {
                    state.related = k.related(&word.term);
                    state.loaded = state.selected;
                }
                if !state.related.is_empty() {
                    heading(&mut side, Icon::Book, &format!("Words with {ch}"));
                    card(&mut side, |ui| {
                        for (n, w) in state.related.iter().enumerate() {
                            let r = row(ui, 102.);
                            if !ui.is_rect_visible(r) {
                                ui.skip_ahead_auto_ids(1);
                                continue;
                            }
                            if n > 0 {
                                line(ui, r.min, r.right_top());
                            }
                            let res = hit(ui, r);
                            let color = hover_color(&res, INK, RED);
                            furigana(
                                ui,
                                rect(r.min + vec2(0., 4.), r.width() - 22., 67.),
                                &w.term,
                                &w.reading,
                                22.,
                                color,
                                FuriganaLayout::Headword,
                            );
                            fit(
                                ui,
                                rect(r.min + vec2(0., 71.), r.width() - 22., 27.),
                                &w.meanings[0],
                                font(14.5),
                                MUTED,
                            );
                            icon(ui, Icon::Next, r.right_center() - vec2(8., 0.), 15., MUTED);
                            if res.clicked() {
                                next = Some(w.clone());
                            }
                        }
                    });
                }
            }
            height = height.max(side.min_rect().height());
        }
        ui.add_space(height);
        if let Some(message) = copied {
            self.notify(message);
        }
        self.trail.push(state);
        if let Some(word) = next {
            self.show_word(word);
            ui.ctx().request_repaint();
        }
    }
}

fn conjugation_dialog_body(ui: &mut Ui, state: &mut WordPage) -> bool {
    use crate::conjugation::groups::{self, Group};
    ui.spacing_mut().scroll = egui::style::ScrollStyle::solid();
    ui.spacing_mut().interact_size.y = 32.;

    let d = &state.details;
    let head = row(ui, 37.);
    fit(
        ui,
        rect(head.min, head.width() - 48., head.height()),
        &format!("Conjugations · {}", d.word.term),
        bold(23.),
        INK,
    );
    let close = button(
        ui,
        rect(head.right_top() - vec2(36., 0.), 36., 36.),
        "",
        Some(Icon::Close),
        Plain,
    );
    ui.add_space(14.);

    let search_row = row(ui, 39.);
    let search_rect = rect(
        search_row.min,
        search_row.width() - 76.,
        search_row.height(),
    );
    let search = edit(
        ui,
        search_rect,
        &format!("conjugation-search-{}", state.id),
        &mut state.conjugation_query,
        "Search forms, readings or usage…",
    );
    let mut changed = search.changed();
    if button(
        ui,
        rect(
            search_row.right_top() - vec2(68., 0.),
            68.,
            search_row.height(),
        ),
        "Clear",
        None,
        Outline,
    ) {
        changed |= !state.conjugation_query.is_empty();
        state.conjugation_query.clear();
        search.request_focus();
    }
    ui.add_space(8.);

    let previous = (state.conjugation_variety, state.conjugation_group);
    ui.scope(|ui| {
        ui.spacing_mut().item_spacing.x = 12.;
        ui.columns(2, |columns| {
            let variety = &mut columns[0];
            para(variety, "Language variety", bold(14.), MUTED);
            variety.add_space(4.);
            let menu_width = variety.available_width();
            let caption = state.conjugation_variety.map_or("All", Section::name);
            dropdown(
                variety,
                "conjugation variety",
                |combo| combo.selected_text(caption).width(menu_width).truncate(),
                |ui| {
                    dropdown_value(ui, &mut state.conjugation_variety, None, "All");
                    for section in Section::ALL {
                        dropdown_value(
                            ui,
                            &mut state.conjugation_variety,
                            Some(section),
                            section.name(),
                        );
                    }
                },
            );

            let selected_variety = state.conjugation_variety;
            let common_groups = if selected_variety.is_none_or(|section| section == Section::Modern)
            {
                d.conjugation
                    .iter()
                    .fold(0, |bits, form| bits | groups::common(form.label))
            } else {
                0
            };
            let available = common_groups
                | d.advanced_conjugation
                    .iter()
                    .filter(|form| selected_variety.is_none_or(|section| form.section == section))
                    .fold(0, |bits, form| bits | form.groups);
            if state.conjugation_group & available == 0 {
                state.conjugation_group = 0;
            }
            let selected = Group::OPTIONS
                .iter()
                .find(|(group, _)| group.bit() == state.conjugation_group)
                .map_or("All forms", |(_, label)| *label);
            let category = &mut columns[1];
            para(category, "Category", bold(14.), MUTED);
            category.add_space(4.);
            let menu_width = category.available_width();
            dropdown(
                category,
                "conjugation group",
                |combo| combo.selected_text(selected).width(menu_width).truncate(),
                |ui| {
                    dropdown_value(ui, &mut state.conjugation_group, 0, "All forms");
                    for (group, label) in Group::OPTIONS {
                        if available & group.bit() != 0 {
                            dropdown_value(ui, &mut state.conjugation_group, group.bit(), label);
                        }
                    }
                },
            );
        });
    });
    changed |= previous != (state.conjugation_variety, state.conjugation_group);
    ui.add_space(12.);
    line(
        ui,
        ui.next_widget_position(),
        ui.next_widget_position() + vec2(ui.available_width(), 0.),
    );
    ui.add_space(10.);

    let group = state.conjugation_group;
    let variety = state.conjugation_variety;
    let query = dictionary::normalize(state.conjugation_query.trim());
    let mut scroll = ScrollArea::vertical()
        .id_salt("conjugation forms")
        .auto_shrink([false, false])
        .scroll_bar_visibility(egui::scroll_area::ScrollBarVisibility::VisibleWhenNeeded)
        .max_height((ui.available_height() - 8.).max(50.));
    if changed {
        scroll = scroll.vertical_scroll_offset(0.);
    }
    let key = (variety, group, query);
    if state
        .conjugation_rows
        .as_ref()
        .is_none_or(|rows| rows.key != key)
    {
        state.conjugation_rows = Some(ConjugationRows::new(d, key));
    }
    let rows = state.conjugation_rows.as_mut().unwrap();
    scroll.show(ui, |ui| {
        rows.show(ui);
    });
    close
}

struct ConjugationRows {
    key: (Option<Section>, i32, String),
    rows: Vec<ConjugationRow>,
    layout: Option<(f32, f32, bool)>,
}

impl ConjugationRows {
    fn new(d: &Details, key: (Option<Section>, i32, String)) -> Self {
        use crate::conjugation::groups;
        let (variety, group, query) = &key;
        let matching = |value: &str| conjugation_search_matches(value, query);
        let mut rows = Vec::new();
        for form in d.conjugation.iter().filter(|form| {
            variety.is_none_or(|section| section == Section::Modern)
                && (*group == 0 || groups::common(form.label) & group != 0)
        }) {
            let readings = d
                .conjugation_readings
                .iter()
                .find(|row| row.label == form.label)
                .into_iter()
                .flat_map(|row| &row.variants)
                .map(String::as_str)
                .collect::<Vec<_>>();
            if !matching(form.label)
                && !matching(Section::Modern.name())
                && !form.variants.iter().any(|v| matching(v))
                && !readings.iter().any(|v| matching(v))
            {
                continue;
            }
            let mut label = form.label.to_owned();
            label[0..1].make_ascii_uppercase();
            rows.push(ConjugationRow::new(
                &label,
                &form.variants.iter().map(String::as_str).collect::<Vec<_>>(),
                &readings,
                None,
                variety.is_none().then_some(Section::Modern),
            ));
        }
        for form in d.advanced_conjugation.iter().filter(|form| {
            variety.is_none_or(|section| form.section == section)
                && (*group == 0 || form.groups & group != 0)
        }) {
            let readings = d
                .advanced_readings
                .iter()
                .filter(|row| row.number == form.number)
                .map(|row| row.spelling.as_str())
                .collect::<Vec<_>>();
            if !matching(form.usage)
                && !matching(&form.spelling)
                && !matching(form.section.name())
                && !readings.iter().any(|v| matching(v))
                && !form.expansion.as_deref().is_some_and(matching)
            {
                continue;
            }
            rows.push(ConjugationRow::new(
                form.usage,
                &[&form.spelling],
                &readings,
                form.expansion.as_deref(),
                variety.is_none().then_some(form.section),
            ));
        }
        Self {
            key,
            rows,
            layout: None,
        }
    }

    fn show(&mut self, ui: &mut Ui) {
        if self.rows.is_empty() {
            para(
                ui,
                if self.key.2.is_empty() {
                    "No conjugations match your filters."
                } else {
                    "No conjugations match your search."
                },
                font(16.),
                MUTED,
            );
            return;
        }
        let show_romaji = ui.ctx().data(|d| {
            d.get_temp::<bool>(Id::unique("show_romaji"))
                .unwrap_or(true)
        });
        let layout = (
            ui.available_width(),
            ui.ctx().pixels_per_point(),
            show_romaji,
        );
        if self.layout != Some(layout) {
            for row in &mut self.rows {
                row.height = None;
            }
            self.layout = Some(layout);
        }
        for row in &mut self.rows {
            row.show(ui, show_romaji);
        }
    }
}

fn conjugation_search_matches(value: &str, normalized_query: &str) -> bool {
    use wana_kana::ConvertJapanese;
    normalized_query.is_empty()
        || dictionary::normalize(value).contains(normalized_query)
        || (normalized_query.is_ascii()
            && value.to_romaji().to_lowercase().contains(normalized_query))
}

struct ConjugationRow {
    label: String,
    spelling: String,
    reading: String,
    roman: String,
    expansion: Option<String>,
    variety: Option<Section>,
    height: Option<f32>,
}

impl ConjugationRow {
    fn new(
        label: &str,
        spellings: &[&str],
        readings: &[&str],
        expansion: Option<&str>,
        variety: Option<Section>,
    ) -> Self {
        use wana_kana::{ConvertJapanese, IsJapaneseChar};
        let mut roman = Vec::new();
        for value in spellings
            .iter()
            .chain(readings)
            .filter(|value| value.chars().all(|c| c.is_kana() || c.is_whitespace()))
        {
            let value = value.to_romaji();
            if !roman.contains(&value) {
                roman.push(value);
            }
        }
        let readings = readings
            .iter()
            .copied()
            .filter(|value| !spellings.contains(value))
            .collect::<Vec<_>>();
        Self {
            label: label.to_owned(),
            spelling: spellings.join(" · "),
            reading: readings.join(" · "),
            roman: roman.join(" · "),
            expansion: expansion.map(str::to_owned),
            variety,
            height: None,
        }
    }

    fn show(&mut self, ui: &mut Ui, show_romaji: bool) {
        // Measure wrapped rows once for this width. Off-screen rows still occupy
        // their full space so the scroll position and scrollbar remain accurate.
        if let Some(height) = self.height
            && !ui.is_rect_visible(rect(
                ui.next_widget_position(),
                ui.available_width(),
                height,
            ))
        {
            row(ui, height);
            return;
        }
        let width = ui.available_width();
        let label_width = (width * 0.36).min(220.);
        let value_width = (width - label_width - 14.).max(1.);
        let painter = ui.painter();
        let label = painter.layout(self.label.clone(), bold(14.), MUTED, label_width);
        let variety = self.variety.map(|section| {
            painter.layout(section.name().to_owned(), font(12.), MUTED, label_width)
        });
        let spelling = painter.layout(self.spelling.clone(), jp(19.), INK, value_width);
        let roman = (show_romaji && !self.roman.is_empty())
            .then(|| painter.layout(self.roman.clone(), font(14.), MUTED, value_width));
        let reading = (!self.reading.is_empty())
            .then(|| painter.layout(self.reading.clone(), jp(14.), MUTED, value_width));
        let expansion = self
            .expansion
            .as_ref()
            .map(|text| painter.layout(text.clone(), jp(14.), MUTED, value_width));
        let value_height = spelling.size().y
            + reading.as_ref().map_or(0., |g| g.size().y + 2.)
            + roman.as_ref().map_or(0., |g| g.size().y + 2.)
            + expansion.as_ref().map_or(0., |g| g.size().y + 2.);
        let label_height = label.size().y + variety.as_ref().map_or(0., |g| g.size().y + 2.);
        let height = label_height.max(value_height) + 14.;
        self.height = Some(height);
        let area = row(ui, height);
        if !ui.is_rect_visible(area) {
            return;
        }
        let label_bottom = label.size().y;
        ui.painter().galley(area.min + vec2(0., 6.), label, MUTED);
        if let Some(variety) = variety {
            ui.painter()
                .galley(area.min + vec2(0., 8. + label_bottom), variety, MUTED);
        }
        let mut pos = area.min + vec2(label_width + 14., 5.);
        let spelling_height = spelling.size().y;
        ui.painter().galley(pos, spelling, INK);
        pos.y += spelling_height + 2.;
        if let Some(reading) = reading {
            let height = reading.size().y;
            ui.painter().galley(pos, reading, MUTED);
            pos.y += height + 2.;
        }
        if let Some(roman) = roman {
            let height = roman.size().y;
            ui.painter().galley(pos, roman, MUTED);
            pos.y += height + 2.;
        }
        if let Some(expansion) = expansion {
            ui.painter().galley(pos, expansion, MUTED);
        }
        line(ui, area.left_bottom(), area.right_bottom());
    }
}

#[test]
fn conjugation_rows_keep_scroll_extent_and_remeasure_when_romaji_changes() {
    let ctx = Context::default();
    setup(&ctx);
    let mut rows = ConjugationRows {
        key: (None, 0, String::new()),
        rows: (0..150)
            .map(|i| {
                ConjugationRow::new(
                    &format!("Form {i}"),
                    &["食べられなかった"],
                    &["たべられなかった"],
                    None,
                    Some(Section::Modern),
                )
            })
            .collect(),
        layout: None,
    };
    let mut draw = |offset, show_romaji| {
        set_show_romaji(&ctx, show_romaji);
        let mut content_height = 0.;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(rect(Pos2::ZERO, 640., 240.)),
                ..Default::default()
            },
            |ui| {
                content_height = ScrollArea::vertical()
                    .max_height(200.)
                    .auto_shrink([false, false])
                    .vertical_scroll_offset(offset)
                    .show(ui, |ui| rows.show(ui))
                    .content_size
                    .y;
            },
        );
        output.textures_delta.clear();
        let painted = output
            .shapes
            .iter()
            .filter_map(|shape| {
                if let egui::Shape::Text(text) = &shape.shape {
                    Some(text.galley.text().to_owned())
                } else {
                    None
                }
            })
            .collect::<Vec<_>>();
        (content_height, painted)
    };
    let (height, first) = draw(0., true);
    assert!(height > 200.);
    assert!(first.iter().any(|text| text == "Form 0"));
    assert!(!first.iter().any(|text| text == "Form 149"));
    let (scrolled_height, last) = draw(height - 200., true);
    assert_eq!(height, scrolled_height);
    assert!(last.iter().any(|text| text == "Form 149"));
    assert!(!last.iter().any(|text| text == "Form 0"));
    let (shorter_height, _) = draw(0., false);
    assert!(shorter_height < height);
}

fn heading(ui: &mut Ui, i: Icon, label: &str) {
    let r = row(ui, 31.);
    icon(ui, i, r.left_center() + vec2(11., 0.), 20., RED);
    text(ui, r.left_center() + vec2(30., 0.), label, bold(20.), INK);
    ui.add_space(12.);
}
pub(super) fn card(ui: &mut Ui, body: impl FnOnce(&mut Ui)) {
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1., LINE))
        .corner_radius(13)
        .inner_margin(19)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            body(ui);
        });
    ui.add_space(15.);
}
pub(super) fn para(ui: &mut Ui, value: &str, f: FontId, c: Color32) {
    let galley = ui
        .painter()
        .layout(value.to_owned(), f, c, ui.available_width());
    let r = row(ui, galley.size().y);
    if ui.is_rect_visible(r) {
        ui.painter().galley(r.min, galley, c);
    }
}
fn key_value(ui: &mut Ui, label: &str, value: &str) {
    if value.is_empty() {
        return;
    }
    let galley = ui
        .painter()
        .layout(value.to_owned(), font(16.), INK, ui.available_width() - 90.);
    let r = row(ui, galley.size().y.max(24.) + 7.);
    text(ui, r.min + vec2(0., 15.), label, bold(14.), MUTED);
    ui.painter().galley(r.min + vec2(90., 3.), galley, INK);
}

fn stroke_kana(term: &str, reading: &str) -> Vec<char> {
    use wana_kana::IsJapaneseChar;

    let mut kana = Vec::new();
    for ch in term.chars().chain(reading.chars()) {
        if (ch.is_kana() || ch == 'ー')
            && !kana.contains(&ch)
            && strokes::stroke_order(ch).is_some()
        {
            kana.push(ch);
        }
    }
    kana
}

#[test]
fn kana_stroke_buttons_cover_spelling_and_reading_once() {
    assert_eq!(stroke_kana("ガッツ", "がっつ"), ['ガ', 'ッ', 'ツ', 'が', 'っ', 'つ']);
    assert_eq!(stroke_kana("食べる", "たべる"), ['べ', 'る', 'た']);
    assert!(stroke_kana("食", "").is_empty());
}

pub(super) fn kanji_panel(ui: &mut Ui, ch: char, k: &Kanji) {
    let r = row(ui, 69.);
    let tile = rect(r.min, 60., 60.);
    ui.painter().rect_filled(tile, 10, rgb(236, 241, 245));
    center(ui, tile.center(), &ch.to_string(), jp(35.), INK);
    let p = r.min + vec2(74., 0.);
    let radical = k
        .radical
        .and_then(|n| char::from_u32(0x2f00 + n as u32 - 1));
    let info = match radical {
        Some(c) => format!("{} strokes   ·   Radical {c}", k.strokes),
        None => format!("{} strokes", k.strokes),
    };
    fit(
        ui,
        rect(p, r.width() - 74., 30.),
        &k.meanings
            .iter()
            .take(3)
            .cloned()
            .collect::<Vec<_>>()
            .join(", "),
        bold(17.),
        INK,
    );
    fit(
        ui,
        rect(p + vec2(0., 29.), r.width() - 74., 27.),
        &info,
        font(14.),
        MUTED,
    );
    let y = ui.next_widget_position();
    line(ui, y, y + vec2(ui.available_width(), 0.));
    ui.add_space(9.);
    key_value(ui, "On’yomi", &k.on.join("、"));
    key_value(ui, "Kun’yomi", &k.kun.join("、"));
}
