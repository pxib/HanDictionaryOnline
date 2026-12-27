use super::*;
use egui::{
    LayerId, ModalResponse, Sense,
    emath::{TSTransform, easing::cubic_out},
    layers::{PaintList, ShapeIdx},
};

const DIALOG_ANIMATION_SECONDS: f32 = 0.50;
const DIALOG_OPEN_SCALE: f32 = 1.3;
const DIALOG_CLOSE_SCALE: f32 = 0.85;

fn animation_progress(elapsed: f64) -> f32 {
    cubic_out((elapsed as f32 / DIALOG_ANIMATION_SECONDS).clamp(0., 1.))
}

fn dialog_scale(progress: f32) -> f32 {
    1. + (DIALOG_OPEN_SCALE - 1.) * (1. - progress)
}

fn centered_scale(center: Pos2, scale: f32) -> TSTransform {
    TSTransform::new(center.to_vec2() * (1. - scale), scale)
}

pub(super) struct DialogFade {
    // Keep the preview texture alive while the outgoing shapes reference it.
    _preview: Option<TextureHandle>,
    layer: LayerId,
    shapes: PaintList,
    start: f64,
    scale: f32,
    center: Pos2,
}

pub(super) fn animated_modal<T>(
    ctx: &Context,
    id: Id,
    frame: Frame,
    progress: f32,
    content: impl FnOnce(&mut Ui) -> T,
) -> ModalResponse<T> {
    offset_modal(ctx, id, frame, progress, 0., content)
}

pub(super) fn offset_modal<T>(
    ctx: &Context,
    id: Id,
    frame: Frame,
    progress: f32,
    offset: f32,
    content: impl FnOnce(&mut Ui) -> T,
) -> ModalResponse<T> {
    let area = Modal::default_area(id).anchor(egui::Align2::CENTER_CENTER, vec2(offset, 0.)).fade_in(false);
    let layer = area.layer();
    let screen = ctx.content_rect();
    let transform = centered_scale(screen.center(), dialog_scale(progress));
    ctx.set_transform_layer(layer, transform);
    let is_top_modal = ctx.memory_mut(|memory| {
        memory.set_modal_layer(layer);
        memory.top_modal_layer() == Some(layer)
    });
    let any_popup_open = egui::Popup::is_any_open(ctx);
    let modal = area.show(ctx, |ui| {
        // The dialog's coordinates scale with its input regions. Keep the backdrop
        // covering the whole screen by mapping it back into those coordinates.
        let backdrop_rect = transform.inverse().mul_rect(screen);
        ui.set_clip_rect(backdrop_rect);
        let sense = Sense::CLICK | Sense::DRAG;
        let mut backdrop = ui.new_child(UiBuilder::new().sense(sense).max_rect(backdrop_rect));
        backdrop.set_min_size(backdrop_rect.size());
        let backdrop_response = backdrop.response();
        // Paint the backdrop first so the closing animation can keep it at full size.
        ui.painter().rect_filled(
            backdrop_rect,
            0,
            Color32::from_black_alpha((100. * progress).round() as u8),
        );
        ui.multiply_opacity(progress);
        let inner = ui
            .scope_builder(UiBuilder::new().sense(sense), |ui| {
                frame.show(ui, content).inner
            })
            .inner;
        (inner, backdrop_response)
    });
    ModalResponse {
        response: modal.response,
        backdrop_response: modal.inner.1,
        inner: modal.inner.0,
        is_top_modal,
        any_popup_open,
    }
}

fn description(ui: &mut Ui, s: &str) {
    let g = ui
        .painter()
        .layout(s.into(), font(16.), INK, ui.available_width());
    let r = row(ui, g.size().y + 16.);
    ui.painter().galley(r.min + vec2(0., 6.), g, INK);
}
fn action(ui: &mut Ui, label: &str, enabled: bool) -> bool {
    ui.add_space(14.);
    let r = row(ui, 44.);
    if enabled {
        button(ui, r, label, None, Primary)
    } else {
        ui.painter().rect_filled(r, 8, LINE);
        center(ui, r.center(), label, bold(16.), MUTED);
        false
    }
}

impl App {
    pub(super) fn show_dialogs(&mut self, ctx: &Context) {
        let now = ctx.input(|i| i.time);
        // Keep the replacement queued while the outgoing frame fades away.
        if self.library.animations && self.dialog_fade.is_some() {
            self.paint_dialog_fade(ctx, now);
            return;
        }
        if let Some(d) = self.dialog.take() {
            self.dialog_fade = None;
            let started = *self.dialog_opened_at.get_or_insert(now);
            let progress = if self.library.animations {
                animation_progress(now - started)
            } else {
                1.
            };
            let preview = match &d {
                Dialog::Scan(scan) => scan.preview.clone(),
                _ => None,
            };
            let layer = self.modal(ctx, d, progress);
            if let Some(previous) = self
                .dialog_layer
                .filter(|previous| Some(*previous) != layer)
            {
                ctx.set_transform_layer(previous, TSTransform::IDENTITY);
            }
            self.dialog_layer = layer;
            if progress < 1. {
                ctx.request_repaint();
            }
            if self.library.animations
                && (self.dialog.is_none() || self.dialog_opened_at.is_none())
                && let Some(layer) = layer
            {
                // Preserve the final painted frame. Closing actions can remove the data
                // used by the dialog, so its interactive body must not run again.
                let center = ctx.content_rect().center();
                let scale = dialog_scale(progress);
                self.dialog_fade = ctx.graphics(|graphics| {
                    graphics.get(layer).map(|shapes| {
                        let mut shapes = shapes.clone();
                        shapes.transform(centered_scale(center, scale));
                        DialogFade {
                            _preview: preview,
                            layer,
                            shapes,
                            start: now,
                            scale,
                            center,
                        }
                    })
                });
                ctx.request_repaint();
            }
            return;
        }
        self.dialog_opened_at = None;
        self.paint_dialog_fade(ctx, now);
    }

    fn paint_dialog_fade(&mut self, ctx: &Context, now: f64) {
        if let Some(layer) = self.dialog_layer.take() {
            ctx.set_transform_layer(layer, TSTransform::IDENTITY);
        }
        if let Some(fade) = &self.dialog_fade {
            let opacity = 1. - animation_progress(now - fade.start);
            if !self.library.animations || opacity == 0. {
                self.dialog_fade = None;
                if self.dialog.is_some() {
                    ctx.request_repaint();
                }
                return;
            }
            let mut shapes = fade.shapes.clone();
            let scale = DIALOG_CLOSE_SCALE + (fade.scale - DIALOG_CLOSE_SCALE) * opacity;
            let end = shapes.next_idx();
            if end.0 > 0 {
                shapes.transform_range(
                    ShapeIdx(1),
                    end,
                    centered_scale(fade.center, scale / fade.scale),
                );
            }
            for index in 0..shapes.next_idx().0 {
                shapes.mutate_shape(ShapeIdx(index), |clipped| {
                    egui::epaint::shape_transform::adjust_colors(
                        &mut clipped.shape,
                        move |color| {
                            if *color != Color32::PLACEHOLDER {
                                *color = color.gamma_multiply(opacity);
                            }
                        },
                    );
                });
            }
            ctx.graphics_mut(|graphics| *graphics.entry(fade.layer) = shapes);
            ctx.request_repaint();
        }
    }

    fn modal(&mut self, ctx: &Context, d: Dialog, progress: f32) -> Option<LayerId> {
        if let Dialog::Scan(scan) = d {
            return Some(self.scan_dialog(ctx, scan, progress));
        }
        if let Dialog::Charts(charts) = d {
            return Some(self.charts_dialog(ctx, charts, progress, None));
        }
        if let Dialog::Handwriting(pad) = d {
            return Some(self.handwriting_dialog(ctx, pad, progress));
        }
        if let Dialog::Strokes(mut preview) = d {
            if charts::fits_preview(ctx) && let Some(charts) = preview.return_to.take() {
                return Some(self.charts_dialog(ctx, *charts, progress, Some(preview)));
            }
            return Some(self.stroke_dialog(ctx, preview, progress));
        }
        if matches!(d, Dialog::Conjugations) {
            return self.conjugation_dialog(ctx, progress);
        }
        if matches!(d, Dialog::Sentences) {
            return self.sentences_dialog(ctx, progress, None);
        }
        if matches!(d, Dialog::CopyText { return_to_sentences: true, .. })
            && ctx.content_rect().width() >= 1228.
        {
            return self.sentences_dialog(ctx, progress, Some(d));
        }
        let heading = match &d {
            Dialog::Save(_) => "Add to list",
            Dialog::Name(Some(_), _) => "Rename list",
            Dialog::Name(None, _) => "New list",
            Dialog::Delete(_) => "Delete list?",
            Dialog::ResetHandwriting => "Reset handwriting?",
            Dialog::Remove(..) => "Remove word?",
            Dialog::Manual(_, None) => "Add a word",
            Dialog::Manual(_, Some(_)) => "Edit word",
            Dialog::About => "About Kotoba",
            Dialog::History => "Search history",
            Dialog::CopyText { is_word: true, .. } => "Copy word",
            Dialog::CopyText { .. } => "Copy sentence",
            Dialog::Conjugations
            | Dialog::Strokes(_)
            | Dialog::Sentences
            | Dialog::Handwriting(_)
            | Dialog::Scan(_)
            | Dialog::Charts(_) => unreachable!(),
        };
        let frame = Frame::new().fill(WHITE).inner_margin(26).corner_radius(16);
        let id = Id::unique(heading);
        let modal = animated_modal(ctx, id, frame, progress, |ui| {
            self.dialog_body(ui, &d, heading)
        });
        if !modal.inner && !modal.should_close() && self.dialog.is_none() {
            self.dialog = Some(d);
        } else if self.dialog.is_none()
            && matches!(d, Dialog::CopyText { return_to_sentences: true, .. })
        {
            self.open(Dialog::Sentences);
            ctx.request_repaint();
        }
        Some(modal.response.layer_id)
    }
    pub(super) fn dialog_body(&mut self, ui: &mut Ui, d: &Dialog, heading: &str) -> bool {
        let mut close = false;
        let ctx = ui.ctx().clone();
        ui.set_width(420.);
        let head = row(ui, 37.);
        text(ui, head.left_center(), heading, bold(23.), INK);
        if button(
            ui,
            rect(head.right_top() - vec2(36., 0.), 36., 36.),
            "",
            Some(Icon::Close),
            Plain,
        ) {
            close = true;
        }
        ui.add_space(15.);
        let max_height = (ctx.content_rect().height() - 255.).clamp(150., 360.);
        match d {
            Dialog::Conjugations
            | Dialog::Strokes(_)
            | Dialog::Sentences
            | Dialog::Handwriting(_)
            | Dialog::Scan(_)
            | Dialog::Charts(_) => unreachable!(),
            Dialog::CopyText {
                is_word,
                pitch,
                sentence,
                translation,
                romaji,
                ..
            } => {
                let options = [
                    (if *is_word { "Word" } else { "Sentence" }, sentence.as_str()),
                    (if *is_word { "Reading" } else { "Translation" }, translation.as_str()),
                    ("With pitch", pitch.as_str()),
                    ("Romaji", romaji.as_str()),
                ];
                let mut selected = Vec::new();
                for (i, (label, value)) in options.into_iter().enumerate() {
                    if value.trim().is_empty() {
                        continue;
                    }
                    let r = row(ui, 46.);
                    let response = hit(ui, r);
                    let checked = &mut self.copy_selected[i];
                    if response.clicked() {
                        *checked = !*checked;
                    }
                    if *checked {
                        selected.push(value);
                    }
                    ui.painter().rect_filled(
                        r,
                        8,
                        hover_color(&response, Color32::TRANSPARENT, BG),
                    );
                    icon(
                        ui,
                        if *checked { Icon::Check } else { Icon::Copy },
                        r.left_center() + vec2(15., 0.),
                        17.,
                        if *checked { RED } else { MUTED },
                    );
                    fit(
                        ui,
                        rect(r.min + vec2(37., 0.), 96., 46.),
                        label,
                        bold(16.),
                        INK,
                    );
                    let preview = rect(r.min + vec2(140., 0.), r.width() - 140., 46.);
                    let color = if *checked { INK } else { MUTED };
                    let mut job = egui::text::LayoutJob::simple_singleline(
                        value.replace(['\r', '\n'], " "),
                        font(15.),
                        color,
                    );
                    job.wrap = egui::text::TextWrapping::truncate_at_width(preview.width());
                    let galley = ui.painter().layout_job(job);
                    let pos = preview.left_center() - vec2(0., galley.size().y / 2.);
                    ui.painter().galley(pos, galley, color);
                    ui.add_space(4.);
                }
                if action(ui, "Copy", !selected.is_empty()) {
                    ctx.copy_text(selected.join("\n"));
                    self.mark_copied(&ctx, if *is_word { "word" } else { "sentence" }, sentence);
                    self.notify(if *is_word { "Word copied" } else { "Sentence copied" });
                    close = true;
                }
            }
            Dialog::About => {
                ScrollArea::vertical()
                    .max_height(ctx.content_rect().height() - 200.)
                    .show(ui, |ui| {
                        description(
                            ui,
                            "Japanese → English dictionary and offline vocabulary practice.",
                        );
                        description(
                            ui,
                            "Search with Ctrl+K. Word searches go to Jisho.org. Kanji and sentence searches run locally. Search Tatoeba and View more sentences send the query to Tatoeba.org. History, lists and FSRS progress stay on this device.",
                        );
                        description(
                            ui,
                            "JMdict and KANJIDIC2 © Electronic Dictionary Research and Development Group, adapted under CC BY-SA 4.0. Online results via Jisho.org. Examples from Tatoeba contributors, CC BY 2.0 FR. See assets/SOURCES.md for credits.",
                        );
                        description(ui, "www.edrdg.org/edrdg/licence.html");
                        description(
                            ui,
                            "Pitch accent data provided by Uros O. through Kanjium (github.com/mifunetoshiro/kanjium), CC BY-SA 4.0.",
                        );
                        description(
                            ui,
                            "Handwriting and stroke order adapted from KanjiVG © Ulrich Apel, CC BY-SA 3.0. kanjivg.tagaini.net",
                        );
                        description(
                            ui,
                            "Offline model trained on KanjiVG, Tomoe by Hiroyuki Komatsu and the Kuzushiji datasets by CODH and NIJL. Model licensed under CC BY-SA 4.0. See assets/SOURCES.md.",
                        );
                    });
                if action(ui, "Copy library location", true) {
                    ctx.copy_text(self.path.display().to_string());
                    self.notify("Library location copied");
                }
            }
            Dialog::History => {
                if self.library.recent.is_empty() {
                    description(ui, "Your last 30 successful lookups will appear here.");
                }
                ScrollArea::vertical()
                    .max_height(max_height)
                    .show(ui, |ui| {
                        for (query, words) in &self.library.recent {
                            let r = row(ui, 50.);
                            let response = hit(ui, r);
                            ui.painter().rect_filled(
                                r,
                                6,
                                hover_color(&response, Color32::TRANSPARENT, BG),
                            );
                            let mut bounds = r.shrink2(vec2(13., 2.));
                            bounds.max.x = r.right() - 28.;
                            let label = super::search_label(ui, query, font(17.), bounds.width());
                            text(ui, bounds.left_center(), &label, font(17.), INK);
                            icon(ui, Icon::Next, r.right_center() - vec2(12., 0.), 16., MUTED);
                            if response.clicked() {
                                self.trail.clear();
                                self.page = Page::Dictionary;
                                self.lookup = Default::default();
                                self.query = query.clone();
                                self.searched = query.clone();
                                self.results = words.clone();
                                self.other_results_open = false;
                                dictionary::prioritize_results(&mut self.results, query);
                                self.new_results = true;
                                self.source = "Saved results  ·  Jisho.org".into();
                                self.pending = None;
                                close = true;
                            }
                        }
                    });
                if !self.library.recent.is_empty() && action(ui, "Clear history", true) {
                    self.library.recent.clear();
                    self.save();
                    close = true;
                }
            }
            Dialog::Save(word) => {
                let r = row(ui, 78.);
                furigana(
                    ui,
                    r,
                    &word.term,
                    &word.reading,
                    24.,
                    INK,
                    FuriganaLayout::Left,
                );
                ui.add_space(6.);
                let mut add = None;
                ScrollArea::vertical()
                    .max_height(max_height - 42.)
                    .show(ui, |ui| {
                        for (i, list) in self.library.lists.iter().enumerate() {
                            let saved = list.words.iter().any(|w| w.same(word));
                            let r = row(ui, 54.);
                            let res = hit(ui, r);
                            ui.painter().rect_filled(
                                r,
                                8,
                                hover_color(&res, Color32::TRANSPARENT, BG),
                            );
                            icon(
                                ui,
                                if saved { Icon::Check } else { Icon::Plus },
                                r.left_center() + vec2(15., 0.),
                                18.,
                                if saved { GREEN } else { RED },
                            );
                            fit(
                                ui,
                                rect(r.min + vec2(37., 0.), r.width() - 112., 54.),
                                &list.name,
                                bold(16.),
                                INK,
                            );
                            if saved {
                                text(
                                    ui,
                                    r.right_center() - vec2(61., 0.),
                                    "Saved",
                                    font(14.),
                                    GREEN,
                                );
                            }
                            if res.clicked() && !saved {
                                add = Some(i);
                            }
                        }
                    });
                if let Some(i) = add {
                    self.library.add(i, word.clone());
                    self.save();
                    self.notify(format!("Added to {}", self.library.lists[i].name));
                    close = true;
                }
                if action(ui, "Create a new list", true) {
                    self.open(Dialog::Name(None, Some(word.clone())));
                }
            }
            Dialog::Name(index, word) => {
                let r = row(ui, 46.);
                let response = edit(ui, r, "name", &mut self.fields[0], "List name");
                let name = self.fields[0].trim().to_owned();
                let valid = self.library.available(&name, *index);
                if !valid && !name.is_empty() {
                    description(ui, "You already have a list with that name.");
                }
                let label = if index.is_some() {
                    "Save changes"
                } else if word.is_some() {
                    "Create list and add word"
                } else {
                    "Create list"
                };
                if action(ui, label, valid)
                    || (valid && response.lost_focus() && ctx.input(|i| i.key_pressed(Key::Enter)))
                {
                    if let Some(i) = index {
                        self.library.lists[*i].name = name;
                    } else {
                        self.library.lists.insert(
                            0,
                            List {
                                name: name.clone(),
                                words: word
                                    .clone()
                                    .into_iter()
                                    .map(|mut word| {
                                        word.inflection = None;
                                        word
                                    })
                                    .collect(),
                            },
                        );
                        if word.is_some() {
                            if let Page::List(i) = self.page {
                                self.page = Page::List(i + 1);
                            }
                            self.notify(format!("Added to {name}"));
                        } else {
                            self.go(Page::List(0));
                        }
                    }
                    self.save();
                    close = true;
                }
            }
            Dialog::Manual(i, editing) => {
                for (idx, hint) in [
                    "Japanese word",
                    "Kana reading (optional)",
                    "English meaning",
                ]
                .into_iter()
                .enumerate()
                {
                    let r = row(ui, 46.);
                    edit(ui, r, hint, &mut self.fields[idx], hint);
                    ui.add_space(10.);
                }
                let valid = !self.fields[0].trim().is_empty() && !self.fields[2].trim().is_empty();
                if action(
                    ui,
                    if editing.is_some() {
                        "Save changes"
                    } else {
                        "Add to list"
                    },
                    valid,
                ) {
                    let mut word = Word::new(
                        self.fields[0].trim(),
                        self.fields[1].trim(),
                        self.fields[2].trim(),
                        "",
                    );
                    let words = &mut self.library.lists[*i].words;
                    if words
                        .iter()
                        .enumerate()
                        .any(|(n, w)| Some(n) != *editing && w.same(&word))
                    {
                        self.notify("This word is already in the list");
                    } else {
                        if let Some(n) = editing {
                            if words[*n].same(&word) {
                                word.kind = words[*n].kind.clone();
                                word.pos = words[*n].pos.clone();
                                word.common = words[*n].common;
                                word.jlpt = words[*n].jlpt.clone();
                                word.meanings.extend_from_slice(&words[*n].meanings[1..]);
                            }
                            words[*n] = word;
                        } else {
                            words.insert(0, word);
                        }
                        self.filter.clear();
                        self.save();
                        self.notify("Word saved");
                        close = true;
                    }
                }
            }
            Dialog::ResetHandwriting => {
                description(
                    ui,
                    "Forget all handwriting choices in this library? The shared model, saved words and search history will be kept.",
                );
                if action(ui, "Forget saved shapes", true) {
                    self.library.handwriting.clear();
                    self.save();
                    close = true;
                }
            }
            Dialog::Delete(i) => {
                description(
                    ui,
                    &format!(
                        "Delete “{}” and the words saved in it? Other lists will be unaffected.",
                        self.library.lists[*i].name
                    ),
                );
                if action(ui, "Delete list", true) {
                    self.library.lists.remove(*i);
                    self.save();
                    self.go(Page::Lists);
                    close = true;
                }
            }
            Dialog::Remove(i, n) => {
                let list = &self.library.lists[*i];
                description(
                    ui,
                    &format!("Remove “{}” from “{}”?", list.words[*n].term, list.name),
                );
                if action(ui, "Remove word", true) {
                    self.library.lists[*i].words.remove(*n);
                    self.save();
                    close = true;
                }
            }
        }
        close
    }
}
