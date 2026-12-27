use super::{input::Action, *};
use crate::ocr::{self, Direction, LineBreaks, Reading};
use image::GrayImage;
use std::sync::{Arc, mpsc};

#[derive(Default)]
pub(super) struct Scan {
    source: Option<Arc<GrayImage>>,
    pub(super) preview: Option<TextureHandle>,
    direction: Direction,
    pending: Option<mpsc::Receiver<Result<Reading, &'static str>>>,
    reading: Reading,
    breaks: LineBreaks,
    draft: String,
    error: Option<&'static str>,
    #[cfg(windows)]
    capture: bool,
}

fn clipboard() -> Result<egui::ColorImage, &'static str> {
    let data = arboard::Clipboard::new()
        .map_err(|_| "Clipboard unavailable. Try again.")?
        .get_image()
        .map_err(|_| "Copy a screenshot or image first.")?;
    if data.width.saturating_mul(data.height) > ocr::MAX_PIXELS {
        return Err("Image too large. Copy a smaller area.");
    }
    Ok(egui::ColorImage::from_rgba_unmultiplied(
        [data.width, data.height],
        &data.bytes,
    ))
}

impl Scan {
    fn load(&mut self, ctx: &Context, image: &egui::ColorImage) {
        let [w, h] = image.size;
        if w == 0 || h == 0 || w.saturating_mul(h) > ocr::MAX_PIXELS {
            self.error = Some("Choose a smaller, nonempty image.");
            return;
        }
        let gray = GrayImage::from_fn(w as u32, h as u32, |x, y| {
            // egui stores premultiplied RGBA. Composite transparency on white.
            let [r, g, b, a] = image.pixels[y as usize * w + x as usize]
                .to_array()
                .map(u32::from);
            image::Luma([((77 * r + 150 * g + 29 * b) / 256 + 255 - a).min(255) as u8])
        });
        let thumb = image::imageops::thumbnail(&gray, w.min(1280) as u32, h.min(600) as u32);
        self.preview = Some(ctx.load_texture(
            "OCR preview",
            egui::ColorImage::from_gray(
                [thumb.width() as usize, thumb.height() as usize],
                thumb.as_raw(),
            ),
            egui::TextureOptions::LINEAR,
        ));
        self.source = Some(Arc::new(gray));
        self.read(ctx);
    }

    fn read(&mut self, ctx: &Context) {
        let Some(image) = self.source.clone() else {
            return;
        };
        let direction = self.direction;
        self.error = None;
        self.reading = Reading::default();
        self.draft.clear();
        TextEdit::store_state(ctx, Id::unique("ocr draft"), Default::default());
        let (send, receive) = mpsc::channel();
        self.pending = Some(receive);
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            let _ = send.send(ocr::recognize(&image, direction, input::QUERY_LIMIT));
            ctx.request_repaint();
        });
    }

    fn show(&mut self, ui: &mut Ui, capture_key: bool) -> Action {
        if let Some(job) = &self.pending {
            match job.try_recv() {
                Err(mpsc::TryRecvError::Empty) => {
                    ui.ctx().request_repaint_after(Duration::from_millis(100))
                }
                result => {
                    self.pending = None;
                    match result.unwrap_or(Err("Could not read the image.")) {
                        Ok(reading) => {
                            self.draft = reading.format(self.breaks);
                            self.reading = reading;
                        }
                        Err(e) => self.error = Some(e),
                    }
                }
            }
        }
        ui.set_width(634.);
        let head = row(ui, 36.);
        text(ui, head.left_center(), "Read Japanese text", bold(23.), INK);
        if button(
            ui,
            rect(head.right_top() - vec2(36., 0.), 36., 36.),
            "",
            Some(Icon::Close),
            Plain,
        ) {
            return Action::Cancel;
        }
        let hint = row(ui, 28.);
        text(
            ui,
            hint.left_center(),
            if capture_key {
                "Ctrl+Shift+O captures from any app. Drag tightly around printed text."
            } else if cfg!(windows) {
                "Ctrl+Shift+O unavailable. Use Select area or paste a screenshot."
            } else {
                "Select a tight crop of printed text. Recognition runs on this device."
            },
            font(15.),
            MUTED,
        );
        ui.add_space(12.);
        let bar = row(ui, 38.);
        if button(ui, rect(bar.min, 123., 38.), "Paste image", None, Outline) {
            match clipboard() {
                Ok(image) => self.load(ui.ctx(), &image),
                Err(e) => self.error = Some(e),
            }
        }
        #[cfg(windows)]
        if button(
            ui,
            rect(bar.min + vec2(131., 0.), 123., 38.),
            "Select area",
            None,
            Outline,
        ) {
            self.capture = true;
        }
        for (offset, width, direction, label) in [
            (309., 75., Direction::Auto, "Auto"),
            (390., 124., Direction::Horizontal, "Horizontal"),
            (520., 114., Direction::Vertical, "Vertical"),
        ] {
            let selected = direction == self.direction;
            if button(
                ui,
                rect(bar.min + vec2(offset, 0.), width, 38.),
                label,
                None,
                if selected { Primary } else { Outline },
            ) && !selected
            {
                self.direction = direction;
                self.read(ui.ctx());
            }
        }
        ui.add_space(14.);
        let area = row(
            ui,
            (ui.ctx().content_rect().height() - 425.).clamp(105., 232.),
        );
        ui.painter()
            .rect(area, 9, BG, Stroke::new(1., LINE), StrokeKind::Inside);
        if let (Some(thumb), Some(source)) = (&self.preview, &self.source) {
            let original = vec2(source.width() as f32, source.height() as f32);
            let scale = (area.shrink(12.).size() / original).min_elem().min(3.);
            ui.painter().image(
                thumb.id(),
                Rect::from_center_size(area.center(), original * scale),
                Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
                WHITE,
            );
        } else {
            center(
                ui,
                area.center() - vec2(0., 14.),
                "Ctrl+V to paste a screenshot",
                bold(17.),
                INK,
            );
            center(
                ui,
                area.center() + vec2(0., 15.),
                "For screen selection, drag around the text or press Esc to cancel.",
                font(14.),
                MUTED,
            );
        }
        ui.add_space(12.);
        let breaks = row(ui, 38.);
        text(ui, breaks.left_center(), "Line breaks", bold(16.), INK);
        for (offset, width, mode, label) in [
            (309., 75., LineBreaks::Smart, "Smart"),
            (390., 124., LineBreaks::Preserve, "Preserve"),
            (520., 114., LineBreaks::Remove, "Remove"),
        ] {
            let selected = mode == self.breaks;
            if button(
                ui,
                rect(breaks.min + vec2(offset, 0.), width, 38.),
                label,
                None,
                if selected { Primary } else { Outline },
            ) && !selected
            {
                self.breaks = mode;
                self.draft = self.reading.format(mode);
                TextEdit::store_state(ui.ctx(), Id::unique("ocr draft"), Default::default());
            }
        }
        let status = row(ui, 40.);
        let message = if self.pending.is_some() {
            "Reading text…"
        } else if self.draft.chars().count() > input::QUERY_LIMIT {
            "Over 500 characters. Remove breaks or shorten the text."
        } else {
            match self.breaks {
                LineBreaks::Smart => "Join wrapped lines and keep likely paragraph breaks.",
                LineBreaks::Preserve => "Keep every detected line or column break.",
                LineBreaks::Remove => "Join all lines without adding spaces.",
            }
        };
        text(
            ui,
            status.left_center(),
            self.error.unwrap_or(message),
            font(15.),
            if self.error.is_some() { RED } else { MUTED },
        );
        let area = row(ui, 84.);
        ui.painter()
            .rect(area, 8, WHITE, Stroke::new(1., LINE), StrokeKind::Inside);
        let mut editor = ui.new_child(UiBuilder::new().max_rect(area.shrink(8.)));
        editor.shrink_clip_rect(area.shrink(6.));
        ScrollArea::vertical()
            .id_salt("OCR output")
            .min_scrolled_height(60.)
            .show(&mut editor, |ui| {
                if ui
                    .add(
                        TextEdit::multiline(&mut self.draft)
                            .id(Id::unique("ocr draft"))
                            .font(font(18.))
                            .desired_width(f32::INFINITY)
                            .desired_rows(2)
                            .interactive(self.pending.is_none())
                            .char_limit(input::QUERY_LIMIT)
                            .frame(Frame::NONE)
                            .hint_text("Recognized text"),
                    )
                    .changed()
                {
                    self.reading.edit(&self.draft);
                }
            });
        ui.add_space(14.);
        let actions = row(ui, 44.);
        let copy = rect(actions.min, 108., 44.);
        if self.pending.is_some() || self.draft.trim().is_empty() {
            ui.painter().rect_filled(copy, 8, LINE);
            center(ui, copy.center(), "Copy", bold(16.), MUTED);
        } else if button(ui, copy, "Copy", None, Outline) {
            ui.ctx().copy_text(self.draft.clone());
        }
        let enabled = !self.draft.trim().is_empty()
            && self.pending.is_none()
            && self.draft.chars().count() <= input::QUERY_LIMIT;
        for (offset, label, style, action) in [
            (226., "Use text", Outline, Action::Insert),
            (108., "Search", Primary, Action::Search),
        ] {
            let r = rect(actions.right_top() - vec2(offset, 0.), 108., 44.);
            if !enabled {
                ui.painter().rect_filled(r, 8, LINE);
                center(ui, r.center(), label, bold(16.), MUTED);
            } else if button(ui, r, label, None, style) {
                return action;
            }
        }
        Action::Stay
    }
}

impl App {
    pub(super) fn paste_scan(&mut self, ctx: &Context) {
        if self.page != Page::Dictionary
            || !self.trail.is_empty()
            || !matches!(self.dialog, None | Some(Dialog::Scan(_)))
        {
            return;
        }
        let paste = ctx.input(|i| {
            i.events.iter().find_map(|e| match e {
                egui::Event::PasteImage(image) => Some(image.clone()),
                _ => None,
            })
        });
        if let Some(image) = paste {
            if self.dialog.is_none() {
                self.open(Dialog::Scan(Box::default()))
            }
            if let Some(Dialog::Scan(scan)) = &mut self.dialog {
                scan.load(ctx, &image)
            }
        }
    }

    #[cfg(windows)]
    pub(crate) fn take_capture_request(&mut self) -> bool {
        if let Some(Dialog::Scan(scan)) = &mut self.dialog {
            std::mem::take(&mut scan.capture)
        } else {
            false
        }
    }

    #[cfg(windows)]
    pub(crate) fn capture_result(
        &mut self,
        ctx: &Context,
        result: Result<egui::ColorImage, &'static str>,
    ) {
        if !matches!(self.dialog, Some(Dialog::Scan(_))) {
            self.open(Dialog::Scan(Box::default()));
        }
        if let Some(Dialog::Scan(scan)) = &mut self.dialog {
            match result {
                Ok(image) => scan.load(ctx, &image),
                Err(e) => scan.error = Some(e),
            }
        }
    }

    pub(super) fn scan_dialog(
        &mut self,
        ctx: &Context,
        mut scan: Box<Scan>,
        progress: f32,
    ) -> egui::LayerId {
        let frame = Frame::new().fill(WHITE).inner_margin(22).corner_radius(16);
        let modal =
            dialogs::animated_modal(ctx, Id::unique("scan"), frame, progress, |ui| scan.show(ui, self.capture_key));
        if !modal.should_close() {
            match modal.inner {
                Action::Cancel => {}
                Action::Stay => self.dialog = Some(Dialog::Scan(scan)),
                action => self.accept_draft(ctx, scan.draft, action),
            }
        }
        modal.response.layer_id
    }
}
