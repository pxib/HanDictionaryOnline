use super::*;
use crate::handwriting::{Example, Ink, Profile, Recognition, Stabilizer, recognize};
use egui::{
    Event, PointerButton, Sense, TextBuffer,
    text::{CCursor, CCursorRange},
};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

pub(super) struct Pad {
    draft: String,
    // Original points stay in the open pad so switching strength is reversible.
    raw: Ink,
    ink: Ink,
    drawing: bool,
    jobs: Sender<(Ink, Sender<Recognition>)>,
    pending: Option<Receiver<Recognition>>,
    recognition: Option<Recognition>,
    // Kept parallel to the draft's Unicode characters until the user accepts.
    choices: Vec<Option<Example>>,
    failed: bool,
}

enum Action {
    Stay,
    Cancel,
    Insert,
    Search,
}

impl App {
    pub(super) fn handwriting_dialog(&mut self, ctx: &Context, mut pad: Box<Pad>) {
        let id = Id::unique("handwriting");
        let previous = self.library.handwriting.stabilizer;
        let modal = Modal::new(id)
            .area(Modal::default_area(id).fade_in(self.library.animations))
            .frame(Frame::new().fill(WHITE).inner_margin(22).corner_radius(16))
            .show(ctx, |ui| pad.show(ui, &mut self.library.handwriting));
        if previous != self.library.handwriting.stabilizer {
            self.save();
        }
        if modal.should_close() {
            return;
        }
        match modal.inner {
            Action::Cancel => {}
            Action::Stay => self.dialog = Some(Dialog::Handwriting(pad)),
            Action::Insert | Action::Search => {
                let profile = &mut self.library.handwriting;
                if !profile.disabled && pad.choices.iter().any(Option::is_some) {
                    profile.learn(pad.choices.into_iter().flatten());
                    self.save();
                }
                self.query = pad.draft;
                let id = Id::unique("query");
                let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
                state
                    .cursor
                    .set_char_range(Some(CCursorRange::one(CCursor::new(
                        self.query.chars().count(),
                    ))));
                state.store(ctx, id);
                if matches!(modal.inner, Action::Search) {
                    self.search(ctx);
                } else {
                    ctx.memory_mut(|m| m.request_focus(id));
                }
            }
        }
    }
}

fn draft_id() -> Id {
    Id::unique("handwriting draft")
}

#[test]
fn refiltering_is_reversible_and_ignores_undone_strokes() {
    let mut pad = Pad::new(&Context::default(), String::new());
    pad.raw = vec![
        vec![
            pos2(0.1, 0.5),
            pos2(0.49, 0.5),
            pos2(0.5, 0.51),
            pos2(0.51, 0.5),
            pos2(0.9, 0.5),
        ],
        vec![pos2(0.3, 0.7)],
    ];
    let first = pad.raw[0].clone();
    pad.filter_from(0, Stabilizer::Strong);
    assert_ne!(pad.ink[0], first);
    assert_eq!(pad.ink[1], pad.raw[1]);
    pad.truncate(1);
    pad.filter_from(0, Stabilizer::Off);
    assert_eq!(pad.ink, vec![first]);
    pad.truncate(0);
    pad.filter_from(0, Stabilizer::Light);
    assert!(pad.ink.is_empty());
}

#[test]
fn edited_characters_are_not_learned() {
    let mut pad = Pad::new(&Context::default(), "日本語".to_owned());
    let recognition = Recognition::default();
    pad.choices[1] = Some(recognition.example('本'));
    pad.choices[2] = Some(recognition.example('語'));
    pad.draft = "日語".into();
    pad.reconcile("日本語");
    assert!(matches!(pad.choices.as_slice(), [None, Some(_)]));
    pad.draft = "和英".into();
    pad.reconcile("日語");
    assert!(pad.choices.iter().all(Option::is_none));
}

impl Pad {
    #[cfg(test)]
    pub(super) fn preview(ctx: &Context) -> Self {
        let mut pad = Self::new(ctx, "日".into());
        let path = |points: &[(f32, f32)]| {
            points
                .iter()
                .map(|&(x, y)| pos2(x / 100., y / 100.))
                .collect()
        };
        pad.raw = vec![
            path(&[(13., 35.), (24., 36.), (76., 32.), (89., 32.)]),
            path(&[
                (54., 9.),
                (53., 18.),
                (49., 79.),
                (48., 93.),
                (46., 88.),
                (50., 40.),
                (42., 52.),
                (30., 66.),
                (15., 77.),
                (8., 80.),
                (23., 67.),
                (42., 49.),
                (51., 38.),
                (56., 45.),
                (72., 62.),
                (83., 70.),
                (92., 74.),
            ]),
            path(&[(30., 72.), (69., 68.)]),
        ];
        pad.filter_from(0, Stabilizer::default());
        let recognition = recognize(&pad.ink);
        let matches = recognition.ranked(&Profile::default(), Some('日'), None);
        assert_eq!(matches[0], '本', "{matches:?}");
        pad.recognition = Some(recognition);
        pad
    }

    pub(super) fn new(ctx: &Context, draft: String) -> Self {
        TextEdit::store_state(ctx, draft_id(), Default::default());
        let (jobs, rx) = mpsc::channel::<(Ink, Sender<Recognition>)>();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            while let Ok(job) = rx.recv() {
                let (ink, reply) = rx.try_iter().last().unwrap_or(job);
                if reply.send(recognize(&ink)).is_ok() {
                    ctx.request_repaint();
                }
            }
        });
        Self {
            choices: vec![None; draft.chars().count()],
            draft,
            raw: vec![],
            ink: vec![],
            drawing: false,
            jobs,
            pending: None,
            recognition: None,
            failed: false,
        }
    }

    fn filter_from(&mut self, first: usize, mode: Stabilizer) {
        self.ink.truncate(first);
        self.ink
            .extend(self.raw[first..].iter().map(|path| mode.smooth(path)));
    }

    fn truncate(&mut self, count: usize) {
        self.raw.truncate(count);
        self.ink.truncate(count);
        self.refresh();
    }

    fn refresh(&mut self) {
        // Replacing the receiver discards late answers after undo or clear.
        self.recognition = None;
        self.pending = None;
        if !self.ink.is_empty() && !self.drawing {
            let (reply, pending) = mpsc::channel();
            self.failed = self.jobs.send((self.ink.clone(), reply)).is_err();
            self.pending = Some(pending);
        }
    }

    fn stabilizer(&mut self, ui: &mut Ui, head: Rect, mode: &mut Stabilizer) {
        let group = rect(head.right_top() - vec2(233., 0.), 186., 34.);
        text(
            ui,
            group.left_center() - vec2(79., 0.),
            "Stabilizer",
            bold(14.),
            MUTED,
        );
        ui.painter().rect_filled(group, 9, BG);
        let options = [
            (Stabilizer::Off, "Off"),
            (Stabilizer::Light, "Light"),
            (Stabilizer::Strong, "Strong"),
        ];
        for (i, (value, label)) in options.into_iter().enumerate() {
            let tile = rect(group.min + vec2(2. + 61. * i as f32, 2.), 60., 30.);
            let response = hit(ui, tile).on_hover_text("Smooth pen strokes and update matches");
            if response.clicked() && *mode != value {
                *mode = value;
                self.filter_from(0, value);
                self.refresh();
            }
            let color = if *mode == value {
                ui.painter().rect_filled(tile, 7, PALE);
                RED
            } else {
                hover_color(&response, MUTED, RED)
            };
            center(ui, tile.center(), label, bold(14.), color);
        }
    }

    fn show(&mut self, ui: &mut Ui, profile: &mut Profile) -> Action {
        let side = (ui.ctx().content_rect().height() - 270.).clamp(240., 316.);
        ui.set_width(side * 2. + 24.);
        let head = row(ui, 34.);
        text(ui, head.left_center(), "Handwriting", bold(23.), INK);
        self.stabilizer(ui, head, &mut profile.stabilizer);
        if button(
            ui,
            rect(head.right_top() - vec2(34., 0.), 34., 34.),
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
            "Write one character at a time. Choose a match to add it to your search.",
            font(15.),
            MUTED,
        );
        ui.add_space(14.);
        let body = row(ui, side);
        let canvas = rect(body.min, side, side);
        self.canvas(ui, canvas, profile.stabilizer);
        let grid = canvas.translate(vec2(side + 24., 0.));
        self.candidates(ui, grid, profile);

        ui.add_space(10.);
        let tools = row(ui, 36.);
        let half = (side - 8.) * 0.5;
        if button(
            ui,
            rect(tools.min, half, 36.),
            "Undo",
            Some(Icon::Back),
            Outline,
        ) {
            self.truncate(self.ink.len().saturating_sub(1));
        }
        if button(
            ui,
            rect(tools.min + vec2(half + 8., 0.), half, 36.),
            "Clear pad",
            None,
            Outline,
        ) {
            self.truncate(0);
        }
        let full = self.draft.chars().count() >= 100;
        text(
            ui,
            pos2(grid.left(), tools.center().y),
            if full {
                "100 characters · Select text to replace"
            } else if profile.disabled {
                "Offline recognition"
            } else {
                "Learns your choices on this device"
            },
            font(14.),
            if full { RED } else { MUTED },
        );
        ui.add_space(18.);
        self.footer(ui)
    }

    fn canvas(&mut self, ui: &mut Ui, r: Rect, mode: Stabilizer) {
        ui.interact(r, Id::unique("ink canvas"), Sense::drag())
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        // Keep all pointer samples between redraws, including very fast strokes
        // and taps. Store pad-relative coordinates to survive window resizing.
        let first = self.raw.len().saturating_sub(usize::from(self.drawing));
        let mut changed = false;
        ui.input(|i| {
            for event in &i.events {
                let (pos, release) = match *event {
                    Event::PointerButton {
                        pos,
                        pressed,
                        button: PointerButton::Primary,
                        ..
                    } => {
                        if pressed && r.contains(pos) && self.raw.len() < 64 {
                            self.raw.push(vec![]);
                            self.drawing = true;
                            changed = true;
                        }
                        (pos, !pressed)
                    }
                    Event::PointerMoved(pos) => (pos, false),
                    Event::PointerGone | Event::WindowFocused(false) if self.drawing => {
                        self.drawing = false;
                        changed = true;
                        continue;
                    }
                    _ => continue,
                };
                if self.drawing {
                    let p = ((r.clamp(pos) - r.min) / r.width()).to_pos2();
                    let path = self.raw.last_mut().unwrap();
                    if path.len() < 2048 && path.last().is_none_or(|last| last.distance(p) > 0.003)
                    {
                        path.push(p);
                        changed = true;
                    }
                    if release {
                        self.drawing = false;
                        changed = true;
                    }
                }
            }
        });
        if changed {
            self.filter_from(first, mode);
            self.refresh();
        }
        let painter = ui.painter().with_clip_rect(r);
        painter.rect(
            r,
            10,
            rgb(253, 251, 246),
            Stroke::new(1., rgb(207, 200, 187)),
            StrokeKind::Inside,
        );
        for [a, b] in [
            [r.center_top(), r.center_bottom()],
            [r.left_center(), r.right_center()],
        ] {
            painter.extend(egui::Shape::dashed_line(
                &[a, b],
                Stroke::new(1., rgb(224, 217, 205)),
                6.,
                5.,
            ));
        }
        for stroke in &self.ink {
            let points: Vec<_> = stroke
                .iter()
                .map(|p| r.min + p.to_vec2() * r.width())
                .collect();
            painter.circle_filled(points[0], 2.5, INK);
            painter.circle_filled(*points.last().unwrap(), 2.5, INK);
            if points.len() > 1 {
                painter.add(egui::Shape::line(points, Stroke::new(5., INK)));
            }
        }
    }

    fn candidates(&mut self, ui: &mut Ui, grid: Rect, profile: &Profile) {
        if let Some(rx) = &self.pending {
            match rx.try_recv() {
                Ok(recognition) => {
                    self.recognition = Some(recognition);
                    self.pending = None;
                }
                Err(TryRecvError::Disconnected) => {
                    self.failed = true;
                    self.pending = None;
                }
                Err(TryRecvError::Empty) => {}
            }
        }
        let matches = self
            .recognition
            .as_ref()
            .map(|recognition| {
                let range = self.selection(ui.ctx());
                let left = range
                    .start
                    .0
                    .checked_sub(1)
                    .and_then(|i| self.draft.chars().nth(i));
                let right = self.draft.chars().nth(range.end.0);
                recognition.ranked(profile, left, right)
            })
            .unwrap_or_default();
        let step = (grid.width() + 8.) / 4.;
        let mut choice = None;
        for index in 0..16 {
            let offset = vec2((index % 4) as f32, (index / 4) as f32) * step;
            let tile = rect(grid.min + offset, step - 8., step - 8.);
            if let Some(&ch) = matches.get(index) {
                let response = ui
                    .interact(tile, Id::unique(("ink match", ch)), Sense::click())
                    .on_hover_cursor(egui::CursorIcon::PointingHand);
                ui.painter().rect(
                    tile,
                    8,
                    hover_color(&response, WHITE, PALE),
                    Stroke::new(1., hover_color(&response, LINE, RED)),
                    StrokeKind::Inside,
                );
                center(ui, tile.center(), &ch.to_string(), font(step * 0.47), INK);
                if response.clicked() {
                    choice = Some(ch);
                }
            } else {
                ui.painter().rect_filled(tile, 8, BG);
            }
        }
        if let Some(ch) = choice {
            self.insert(ui.ctx(), ch);
            return;
        }
        if matches.is_empty() {
            let hint = if self.failed {
                "Recognition unavailable"
            } else if self.pending.is_some() {
                "Recognizing…"
            } else {
                "Matches will appear here"
            };
            let label = Rect::from_center_size(grid.center(), vec2(202., 38.));
            ui.painter().rect_filled(label, 8, WHITE);
            center(ui, label.center(), hint, font(15.), MUTED);
        }
    }

    fn selection(&self, ctx: &Context) -> std::ops::Range<egui::text::CharIndex> {
        TextEdit::load_state(ctx, draft_id())
            .unwrap_or_default()
            .cursor
            .char_range()
            .unwrap_or_else(|| CCursorRange::one(CCursor::new(self.choices.len())))
            .as_sorted_char_range()
    }

    fn insert(&mut self, ctx: &Context, ch: char) {
        let id = draft_id();
        let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
        let range = self.selection(ctx);
        if self.choices.len() >= 100 && range.is_empty() {
            return;
        }
        let example = self.recognition.as_ref().map(|r| r.example(ch));
        self.choices.splice(range.start.0..range.end.0, [example]);
        self.draft.delete_char_range(range.clone());
        self.draft.insert_text(&ch.to_string(), range.start);
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(range.start.0 + 1))));
        state.store(ctx, id);
        self.truncate(0);
        ctx.request_repaint();
    }

    // Typing, backspacing, pasting or undoing can invalidate a selection.
    // Retain only unchanged characters on either side of the edited span.
    fn reconcile(&mut self, old: &str) {
        let prefix = old
            .chars()
            .zip(self.draft.chars())
            .take_while(|(a, b)| a == b)
            .count();
        let len = self.draft.chars().count();
        let suffix = old
            .chars()
            .rev()
            .zip(self.draft.chars().rev())
            .take(self.choices.len().min(len) - prefix)
            .take_while(|(a, b)| a == b)
            .count();
        self.choices.splice(
            prefix..self.choices.len() - suffix,
            std::iter::repeat_n(None, len - prefix - suffix),
        );
    }

    fn footer(&mut self, ui: &mut Ui) -> Action {
        let footer = row(ui, 46.);
        let field = rect(footer.min, footer.width() - 234., 46.);
        ui.painter()
            .rect(field, 8, WHITE, Stroke::new(1., LINE), StrokeKind::Inside);
        let editor = rect(field.min + vec2(10., 2.), field.width() - 50., 42.);
        let before = self.draft.clone();
        ui.place(
            editor,
            TextEdit::singleline(&mut self.draft)
                .id(draft_id())
                .char_limit(100)
                .frame(Frame::NONE)
                .align(egui::Align2::LEFT_CENTER)
                .font(font(18.))
                .hint_text("Search text"),
        );
        if !self.draft.is_empty()
            && button(
                ui,
                rect(field.right_top() + vec2(-38., 5.), 35., 36.),
                "",
                Some(Icon::Close),
                Plain,
            )
        {
            self.draft.clear();
            TextEdit::store_state(ui.ctx(), draft_id(), Default::default());
        }
        if before != self.draft {
            self.reconcile(&before);
        }
        if button(
            ui,
            rect(field.right_top() + vec2(12., 0.), 104., 46.),
            "Use text",
            None,
            Outline,
        ) {
            return Action::Insert;
        }
        let submit = rect(footer.right_top() - vec2(108., 0.), 108., 46.);
        if self.draft.trim().is_empty() {
            ui.painter().rect_filled(submit, 8, LINE);
            center(ui, submit.center(), "Search", bold(16.), MUTED);
        } else if button(ui, submit, "Search", None, Primary)
            || ui.input(|i| i.key_pressed(Key::Enter))
        {
            return Action::Search;
        }
        Action::Stay
    }
}
