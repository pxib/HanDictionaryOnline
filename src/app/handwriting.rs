use super::input::Action;
use super::*;
use crate::handwriting::{Example, Ink, Profile, Recognition, Stabilizer, recognize};
use egui::{Event, PointerButton, Sense};
use std::sync::mpsc::{self, Receiver, Sender, TryRecvError};

// Only the current question keeps its ink. No candidate list or learning
// samples are exposed to the dictionary from practice.
pub(super) struct Writing {
    pad: Pad,
    checking: bool,
    guess: Option<char>,
}

impl Writing {
    pub(super) fn new(ctx: &Context) -> Self {
        Self {
            pad: Pad::with_worker(ctx, String::new()),
            checking: false,
            guess: None,
        }
    }

    pub(super) fn show(
        &mut self,
        ui: &mut Ui,
        q: &crate::quiz::Question,
        profile: &Profile,
        keyboard: bool,
        active: bool,
    ) -> quiz_view::Action {
        use quiz_view::{Action as QuizAction, centered};
        let ch = q.id.chars().next().unwrap();
        let k = crate::kanji::kanji(ch).unwrap();
        let picked = q.pick.is_some();
        let side = (ui.ctx().content_rect().height() - 360.)
            .clamp(220., 350.)
            .min(ui.available_width() * 0.44);
        let body = row(ui, side + 86.);
        let clue_card = rect(body.min, body.width() - side - 56., body.height());
        quiz_view::prompt_card(ui, clue_card);
        panel(
            ui,
            rect(
                body.right_top() - vec2(side + 40., 0.),
                side + 40.,
                body.height(),
            ),
        );
        let canvas = rect(body.right_top() + vec2(-side - 20., 20.), side, side);
        let left = rect(body.min + vec2(16., 20.), clue_card.width() - 32., side);
        let c = left.center();
        let band = |dy: f32, h: f32| rect(pos2(left.left(), c.y + dy - h / 2.), left.width(), h);
        let tools = rect(canvas.left_bottom() + vec2(0., 10.), side, 38.);
        let pad = &mut self.pad;
        if picked || !active || self.checking {
            pad.paint(ui, canvas);
        } else {
            pad.canvas(ui, canvas, profile.stabilizer);
        }
        ui.add_space(if quiz_view::compact(ui) { 9. } else { 14. });
        if picked {
            let open = hit(ui, left).on_hover_text("Open word page");
            center(ui, c - vec2(0., 89.), "Correct kanji", bold(16.), RED);
            center(ui, c - vec2(0., 28.), &q.id, jp(70.), INK);
            centered(ui, band(41., 38.), &q.clue(), bold(21.), INK);
            centered(
                ui,
                band(84., 37.),
                &format!("{}    {}", q.word.term, q.word.reading),
                font(18.),
                MUTED,
            );
            if let Some(guess) = self.guess {
                center(
                    ui,
                    tools.center() - vec2(24., 0.),
                    "Recognized as",
                    bold(15.),
                    MUTED,
                );
                center(
                    ui,
                    tools.center() + vec2(60., 0.),
                    &guess.to_string(),
                    jp(32.),
                    INK,
                );
            } else {
                centered(ui, tools, "No answer submitted", bold(17.), INK);
            }
            if open.clicked() {
                return QuizAction::Open(Box::new(q.word.clone()));
            }
            if button(
                ui,
                Rect::from_center_size(pos2(c.x, tools.center().y), vec2(156., 38.)),
                "Stroke order",
                Some(Icon::Pen),
                Outline,
            ) {
                return QuizAction::Strokes(ch);
            }
            return QuizAction::None;
        }
        let readings =
            k.on.iter()
                .take(2)
                .chain(k.kun.iter().take(2))
                .cloned()
                .collect::<Vec<_>>()
                .join("、");
        center(ui, c - vec2(0., 90.), q.prompt(), bold(17.), RED);
        centered(ui, band(-44., 54.), &q.clue(), title(28.), INK);
        centered(ui, band(3., 40.), &readings, font(19.), MUTED);
        let mask = q.word.term.replace(ch, "□");
        let context = format!("{mask}    {}", q.word.reading.replace(ch, "□"));
        centered(ui, band(66., 48.), &context, jp(24.), INK);
        let n = pad.ink.len();
        let count = if k.strokes == 1 {
            "1 stroke".to_owned()
        } else {
            format!("{} strokes", k.strokes)
        };
        let counter = Rect::from_center_size(pos2(c.x, tools.center().y), vec2(130., 34.));
        ui.painter().rect_filled(counter, 17, rgb(237, 242, 245));
        center(
            ui,
            counter.center(),
            &format!("{n} / {count}"),
            bold(15.),
            INK,
        );
        let half = (side - 8.) * 0.5;
        if !self.checking {
            if button(
                ui,
                rect(tools.min, half, 38.),
                "Undo",
                Some(Icon::Back),
                Outline,
            ) {
                pad.truncate(n.saturating_sub(1));
            }
            if button(
                ui,
                rect(tools.min + vec2(half + 8., 0.), half, 38.),
                "Clear pad",
                None,
                Outline,
            ) {
                pad.truncate(0);
            }
        }
        let bar = row(ui, 46.);
        if button(ui, rect(bar.min, 96., 44.), "Skip", Some(Icon::Next), Plain) {
            return QuizAction::Skip;
        }
        let check = rect(bar.right_top() - vec2(174., 0.), 174., 44.);
        if !self.checking {
            if button(
                ui,
                rect(check.min - vec2(144., 0.), 132., 44.),
                "I don’t know",
                None,
                Plain,
            ) {
                return QuizAction::Grade(false);
            }
            if !pad.ink.is_empty() && !pad.drawing {
                self.checking = button(ui, check, "Check answer", None, Primary)
                    || keyboard && quiz_view::pressed(ui, Key::Enter);
                if self.checking {
                    pad.refresh();
                }
            } else {
                ui.painter().rect_filled(check, 8, LINE);
                center(ui, check.center(), "Check answer", bold(16.), MUTED);
            }
        }
        if self.checking {
            pad.poll();
            if pad.failed {
                return QuizAction::RecognitionFailed;
            }
            if pad.pending.is_none() {
                self.guess = pad.recognition.as_ref().and_then(|r| r.quiz_guess(profile));
                return QuizAction::Checked(self.guess == Some(ch));
            }
            ui.painter().rect_filled(check, 8, LINE);
            center(ui, check.center(), "Checking…", bold(16.), MUTED);
        }
        QuizAction::None
    }
}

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

impl App {
    pub(super) fn handwriting_dialog(
        &mut self,
        ctx: &Context,
        mut pad: Box<Pad>,
        progress: f32,
    ) -> egui::LayerId {
        let id = Id::unique("handwriting");
        let previous = self.library.handwriting.stabilizer;
        let frame = Frame::new().fill(WHITE).inner_margin(22).corner_radius(16);
        let modal = dialogs::animated_modal(ctx, id, frame, progress, |ui| {
            pad.show(ui, &mut self.library.handwriting)
        });
        if previous != self.library.handwriting.stabilizer {
            self.save();
        }
        if modal.should_close() {
            return modal.response.layer_id;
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
                self.accept_draft(ctx, pad.draft, modal.inner);
            }
        }
        modal.response.layer_id
    }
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
        input::reset(ctx);
        Self::with_worker(ctx, draft)
    }

    fn with_worker(ctx: &Context, draft: String) -> Self {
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
        self.drawing = false;
        self.pending = None;
        self.recognition = None;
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
        if self.canvas(ui, canvas, profile.stabilizer) {
            self.refresh();
        }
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
            self.refresh();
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
        let full = self.draft.chars().count() >= input::QUERY_LIMIT;
        text(
            ui,
            pos2(grid.left(), tools.center().y),
            if full {
                "Text full · Select text to replace"
            } else if profile.disabled {
                "Offline recognition"
            } else {
                "Learns your choices on this device"
            },
            font(14.),
            if full { RED } else { MUTED },
        );
        ui.add_space(18.);
        let before = self.draft.clone();
        let action = input::footer(ui, &mut self.draft);
        if before != self.draft {
            self.reconcile(&before);
        }
        action
    }

    fn canvas(&mut self, ui: &mut Ui, r: Rect, mode: Stabilizer) -> bool {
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
                        if pressed
                            && r.contains(pos)
                            && ui.clip_rect().contains(pos)
                            && self.raw.len() < 64
                        {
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
        }
        self.paint(ui, r);
        changed
    }

    fn paint(&self, ui: &Ui, r: Rect) {
        let painter = ui.painter().with_clip_rect(r.intersect(ui.clip_rect()));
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

    fn poll(&mut self) {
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
    }

    fn candidates(&mut self, ui: &mut Ui, grid: Rect, profile: &Profile) {
        self.poll();
        let matches = self
            .recognition
            .as_ref()
            .map(|recognition| {
                let range = input::selection(ui.ctx(), self.choices.len());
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

    fn insert(&mut self, ctx: &Context, ch: char) {
        if let Some(range) = input::insert(ctx, &mut self.draft, ch.encode_utf8(&mut [0; 4])) {
            let example = self.recognition.as_ref().map(|r| r.example(ch));
            self.choices.splice(range, [example]);
            self.truncate(0);
        }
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
}
