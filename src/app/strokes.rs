//! Offline stroke playback in the original 109-unit KanjiVG view box.
use super::*;
use crate::handwriting::Ink;

static CURVES: &[u8] = include_bytes!(concat!(env!("OUT_DIR"), "/curves.bin"));
static VARIANTS: &[(char, &str, usize)] = include!(concat!(env!("OUT_DIR"), "/variants.rs"));

fn stroke_color(index: usize, colorful: bool) -> Color32 {
    if !colorful {
        return INK;
    }
    const COLORS: [Color32; 8] = [
        rgb(43, 96, 168),
        rgb(193, 108, 23),
        GREEN,
        rgb(125, 77, 168),
        rgb(16, 128, 154),
        rgb(174, 62, 113),
        rgb(106, 125, 39),
        rgb(119, 77, 56),
    ];
    COLORS[index % COLORS.len()]
}

fn variants(ch: char) -> &'static [(char, &'static str, usize)] {
    let start = VARIANTS.partition_point(|entry| entry.0 < ch);
    let end = VARIANTS.partition_point(|entry| entry.0 <= ch);
    &VARIANTS[start..end]
}

/// Only sample a character when its preview opens. The guide and moving
/// pen share the same samples, including the original joins between cubics.
pub(super) fn stroke_order(ch: char) -> Option<impl FnOnce() -> Ink> {
    let offset = crate::handwriting::curve_offset(ch)?;
    Some(move || sample_paths(offset))
}

fn sample_paths(offset: usize) -> Ink {
    let mut data = &CURVES[offset + 1..];
    let mut paths = Vec::with_capacity(CURVES[offset] as usize);
    for _ in 0..CURVES[offset] {
        let segments = data[0] as usize;
        let (bytes, rest) = data[1..].split_at((1 + segments * 3) * 4);
        data = rest;
        let mut points = bytes.as_chunks::<4>().0.iter().map(|&[a, b, c, d]| {
            pos2(
                f32::from(i16::from_le_bytes([a, b])) / 100.,
                f32::from(i16::from_le_bytes([c, d])) / 100.,
            )
        });
        let mut path = vec![points.next().unwrap()];
        for _ in 0..segments {
            append_cubic(
                &mut path,
                points.next().unwrap(),
                points.next().unwrap(),
                points.next().unwrap(),
            );
        }
        paths.push(path);
    }
    paths
}

fn append_cubic(path: &mut Vec<Pos2>, b: Pos2, c: Pos2, d: Pos2) {
    let a = *path.last().unwrap();
    // Linear interpolation error is bounded by max |B''| / (8 n²).
    // At 350 points this tolerance is about 0.05 screen points.
    let curvature = ((b - a) - (c - b))
        .length()
        .max(((c - b) - (d - c)).length());
    let n = (0.75 * curvature / 0.015).sqrt().ceil().max(1.) as usize;
    for i in 1..n {
        let t = i as f32 / n as f32;
        let bc = b.lerp(c, t);
        let left = a.lerp(b, t).lerp(bc, t);
        let right = bc.lerp(c.lerp(d, t), t);
        path.push(left.lerp(right, t));
    }
    path.push(d);
}

#[derive(Default)]
struct Practice {
    completed: usize,
    trace: Vec<Pos2>,
    retry: bool,
    hint_start: Option<f64>,
}

fn path_length(points: &[Pos2]) -> f32 {
    points.windows(2).map(|p| p[0].distance(p[1])).sum()
}

fn hint_fraction(target: &[Pos2], elapsed: f64) -> f32 {
    // Cap travel at 36 KanjiVG units per second and pause before repeating.
    let duration = (f64::from(path_length(target)) / 36.).max(1.28);
    (elapsed.rem_euclid(duration + 0.32) / duration).min(1.) as f32
}

// Compare at equal fractions of distance so drawing speed doesn't matter.
fn follows(trace: &[Pos2], target: &[Pos2]) -> bool {
    let expected = path_length(target);
    let actual = path_length(trace);
    let tolerance = (expected * 0.35).clamp(4., 9.);
    actual >= expected * 0.45
        && actual <= expected * 1.65 + 2.
        && (0..=24).all(|i| {
            let fraction = i as f32 / 24.;
            let a = partial_path(trace, fraction);
            let b = partial_path(target, fraction);
            a.last().unwrap().distance(*b.last().unwrap()) <= tolerance
        })
}

impl Practice {
    fn input(&mut self, ui: &mut Ui, square: Rect, target: &[Pos2]) {
        let response = ui
            .interact(square, Id::unique("stroke practice"), egui::Sense::drag())
            .on_hover_cursor(egui::CursorIcon::Crosshair);
        let local =
            |pos: Pos2| ((square.clamp(pos) - square.min) * (109. / square.width())).to_pos2();
        if response.drag_started_by(egui::PointerButton::Primary)
            && let Some(start) = ui.input(|i| i.pointer.press_origin())
        {
            self.trace = vec![local(start)];
            self.retry = false;
        }
        if self.trace.is_empty() {
            return;
        }
        if let Some(pos) = response.interact_pointer_pos() {
            let point = local(pos);
            if self.trace.last().unwrap().distance(point) > 0.4 {
                self.trace.push(point);
            }
        }
        if response.drag_stopped() {
            self.hint_start = None;
            self.retry = !follows(&self.trace, target);
            if !self.retry {
                self.completed += 1;
            }
            self.trace.clear();
            ui.ctx().request_repaint();
        }
    }
}

pub(super) struct Preview {
    pub(super) return_to: Option<Box<charts::Charts>>,
    ch: char,
    form: &'static str,
    paths: Ink,
    // The integer part counts completed strokes, the fraction follows the
    // distance travelled on the next path, including a brief pen lift.
    position: f32,
    playing: bool,
    looping: bool,
    guide: bool,
    colorful: bool,
    numbers: bool,
    speed: f32,
    last: Option<f64>,
    practice: Option<Practice>,
}

impl Preview {
    #[cfg(test)]
    pub(super) fn sample() -> Self {
        let mut preview = Self::new('永', stroke_order('永').unwrap()(), false);
        preview.position = 3.55;
        preview
    }
    pub(super) fn new(ch: char, paths: Ink, playing: bool) -> Self {
        Self {
            return_to: None,
            ch,
            form: "Default",
            paths,
            position: 0.,
            playing,
            looping: false,
            guide: true,
            colorful: true,
            numbers: false,
            speed: 1.,
            last: None,
            practice: None,
        }
    }

    fn select_form(&mut self, label: &'static str, offset: usize) {
        self.form = label;
        self.paths = sample_paths(offset);
        if self.practice.is_some() {
            self.practice = Some(Practice::default());
        }
        self.position = 0.;
        self.last = None;
    }

    fn advance(&mut self, now: f64) {
        let Some(last) = self.last.replace(now) else {
            return;
        };
        if !self.playing {
            return;
        }
        let count = self.paths.len() as f32;
        let mut remaining = ((now - last) as f32).clamp(0., 0.1) * self.speed;
        if self.looping && self.position >= count {
            self.position = 0.;
        }
        while remaining > 0. && self.position < count {
            let index = self.position as usize;
            // Drawing uses 80% of each interval. Limit the pen to 60 units/s at 1×.
            let duration = (path_length(&self.paths[index]) / 48.).max(0.85);
            let next = (index + 1) as f32;
            let time_to_next = (next - self.position) * duration;
            if remaining < time_to_next {
                self.position += remaining / duration;
                break;
            }
            self.position = next;
            remaining -= time_to_next;
            if self.looping && self.position == count {
                self.position = 0.;
            }
        }
        if self.position >= count && !self.looping {
            self.playing = false;
        }
    }

    fn step(&mut self, forward: bool) {
        self.playing = false;
        self.position = if forward {
            (self.position.floor() + 1.).min(self.paths.len() as f32)
        } else {
            (self.position.ceil() - 1.).max(0.)
        };
    }

    fn draw(&mut self, ui: &Ui, square: Rect) {
        let painter = ui.painter();
        painter.rect(square, 11, BG, Stroke::new(1., LINE), StrokeKind::Inside);
        for (a, b) in [
            (square.left_center(), square.right_center()),
            (square.center_top(), square.center_bottom()),
        ] {
            painter.add(egui::Shape::dashed_line(
                &[a, b],
                Stroke::new(1., rgb(215, 210, 200)),
                5.,
                5.,
            ));
        }
        let scale = square.width() / 109.;
        let map = |point: Pos2| square.min + point.to_vec2() * scale;
        let pen = 3.2 * scale;
        let path = |points: &[Pos2], color| {
            painter.add(egui::Shape::line(
                points.iter().copied().map(map).collect(),
                Stroke::new(pen, color),
            ));
            for point in [points[0], points[points.len() - 1]] {
                painter.circle_filled(map(point), pen * 0.5, color);
            }
        };
        if self.guide || self.practice.is_some() {
            for stroke in &self.paths {
                path(stroke, rgb(222, 219, 210));
            }
        }
        if let Some(practice) = &mut self.practice {
            for stroke in &self.paths[..practice.completed] {
                path(stroke, GREEN);
            }
            if let Some(target) = self.paths.get(practice.completed) {
                path(target, rgb(238, 161, 144));
                let start = map(target[0]);
                painter.circle_filled(start, pen, RED);
                painter.circle_filled(start, pen * 0.55, WHITE);
                if practice.trace.is_empty() {
                    let now = ui.input(|i| i.time);
                    let start = *practice.hint_start.get_or_insert(now);
                    let hint = partial_path(target, hint_fraction(target, now - start));
                    painter.circle_filled(map(*hint.last().unwrap()), pen * 0.75, RED);
                    ui.ctx().request_repaint();
                } else {
                    path(&practice.trace, INK);
                }
            }
            return;
        }
        let active = (self.position.ceil() as usize).saturating_sub(1);
        for (index, stroke) in self.paths[..active].iter().enumerate() {
            path(stroke, stroke_color(index, self.colorful));
        }
        let current = &self.paths[active];
        // Only the pen tip fades during the lift.
        let progress = self.position - active as f32;
        let fraction = (progress / 0.8).min(1.);
        let fade = egui::remap_clamp(progress, 0.8..=1., 0.0..=1.0);
        let visible = partial_path(current, fraction);
        path(&visible, stroke_color(active, self.colorful));
        if self.numbers {
            let count = if self.guide {
                self.paths.len()
            } else {
                active + 1
            };
            let mut centers = Vec::with_capacity(count);
            for (index, stroke) in self.paths[..count].iter().enumerate() {
                let start = map(stroke[0]);
                let direction = (stroke[0] - stroke[1]).normalized();
                let center = number_center(square, start, direction, &centers);
                centers.push(center);
                let color = stroke_color(index, self.colorful);
                painter.line_segment([start, center], Stroke::new(1.5, color));
                painter.circle_filled(center, 10., WHITE);
                painter.circle_stroke(center, 10., Stroke::new(1.5, color));
                painter.text(
                    center,
                    egui::Align2::CENTER_CENTER,
                    index + 1,
                    bold(13.),
                    color,
                );
            }
        }
        if fade < 1. {
            let tip = map(*visible.last().unwrap());
            painter.circle_filled(tip, pen * 0.8, RED.gamma_multiply(1. - fade));
            painter.circle_filled(tip, pen * 0.32, WHITE.gamma_multiply(1. - fade));
        }
    }

    fn controls(&mut self, ui: &mut Ui, area: Rect) {
        let p = area.min;
        let w = area.width();
        let count = self.paths.len() as f32;
        let at = |y, height| rect(p + vec2(0., y), w, height);
        if let Some(practice) = &mut self.practice {
            let done = practice.completed == self.paths.len();
            let title = if done {
                "Well done!".to_owned()
            } else {
                format!("Stroke {} of {}", practice.completed + 1, self.paths.len())
            };
            text(ui, at(0., 28.).left_center(), &title, bold(19.), INK);
            let hint = if done {
                "All strokes complete."
            } else if practice.retry {
                "Try again from the red ring."
            } else {
                "Start at the red ring."
            };
            fit(
                ui,
                at(44., 26.),
                hint,
                bold(16.),
                if practice.retry { RED } else { GREEN },
            );
            if !done {
                fit(
                    ui,
                    at(73., 25.),
                    "Trace in the dot’s direction.",
                    font(15.),
                    INK,
                );
                fit(ui, at(100., 25.), "Lift after each stroke.", font(15.), INK);
            }
            if button(
                ui,
                at(165., 40.),
                if done { "Practice again" } else { "Start over" },
                Some(Icon::History),
                Primary,
            ) {
                *practice = Practice::default();
            }
            if button(ui, at(225., 40.), "Back to playback", None, Outline) {
                self.practice = None;
            }
            return;
        }
        let timeline = at(33., 28.);
        let scrub = ui
            .interact(
                timeline,
                Id::unique("stroke timeline"),
                egui::Sense::click_and_drag(),
            )
            .on_hover_cursor(egui::CursorIcon::PointingHand);
        if let Some(pos) = scrub.interact_pointer_pos() {
            self.position = ((pos.x - p.x) / w).clamp(0., 1.) * count;
            self.playing = false;
        }
        let ctx = ui.ctx().clone();
        let enabled = ui.is_enabled();
        let key = |k| enabled && ctx.input(|i| i.key_pressed(k));
        let play = if self.playing {
            "Pause"
        } else if self.position == count {
            "Replay"
        } else {
            "Play"
        };
        if button(
            ui,
            rect(p + vec2(0., 70.), 46., 40.),
            "",
            Some(Icon::Back),
            Outline,
        ) || key(Key::ArrowLeft)
        {
            self.step(false);
        }
        if button(
            ui,
            rect(p + vec2(54., 70.), w - 108., 40.),
            play,
            None,
            Primary,
        ) || key(Key::Space)
        {
            if self.position == count {
                self.position = 0.;
            }
            self.playing = !self.playing;
        }
        if button(
            ui,
            rect(p + vec2(w - 46., 70.), 46., 40.),
            "",
            Some(Icon::Next),
            Outline,
        ) || key(Key::ArrowRight)
        {
            self.step(true);
        }
        if button(ui, at(119., 34.), "Restart", Some(Icon::History), Outline) {
            self.position = 0.;
            self.playing = true;
        }
        text(
            ui,
            at(0., 28.).left_center(),
            &format!(
                "Stroke {} of {}",
                self.position.ceil().max(1.) as usize,
                self.paths.len()
            ),
            bold(19.),
            INK,
        );
        let bar = timeline.shrink2(vec2(0., 10.));
        let step = w / count;
        for i in 0..self.paths.len() {
            let start = bar.min + vec2(i as f32 * step, 0.);
            let width = step - 2.;
            ui.painter()
                .rect_filled(rect(start, width, bar.height()), 3, LINE);
            let done = (self.position - i as f32).clamp(0., 1.);
            if done > 0. {
                ui.painter()
                    .rect_filled(rect(start, width * done, bar.height()), 3, RED);
            }
        }
        ui.painter()
            .circle_filled(bar.left_center() + vec2(self.position * step, 0.), 6., RED);
        text(
            ui,
            at(164., 24.).left_center(),
            "Playback speed",
            bold(14.),
            MUTED,
        );
        for (i, (speed, label)) in [(0.5, "0.5×"), (1., "1×"), (2., "2×")]
            .into_iter()
            .enumerate()
        {
            let width = (w + 6.) / 3.;
            if button(
                ui,
                rect(p + vec2(i as f32 * width, 193.), width - 6., 32.),
                label,
                None,
                if self.speed == speed {
                    Primary
                } else {
                    Outline
                },
            ) {
                self.speed = speed;
            }
        }
        let width = (w - 8.) / 2.;
        let mut options = ui.new_child(
            UiBuilder::new()
                .max_rect(rect(p + vec2(0., 239.), width, 32.))
                .layout(egui::Layout::left_to_right(egui::Align::Center)),
        );
        options.spacing_mut().interact_size.y = 32.;
        options.style_mut().override_font_id = Some(font(15.));
        dropdown(
            &mut options,
            "stroke options",
            |combo| {
                combo
                    .width(width)
                    .selected_text("Options")
                    .close_behavior(egui::PopupCloseBehavior::CloseOnClickOutside)
            },
            |ui| {
                if dropdown_item(ui, self.guide, "Guide").clicked() {
                    self.guide = !self.guide;
                }
                if dropdown_item(ui, self.colorful, "Different colors").clicked() {
                    self.colorful = !self.colorful;
                }
                if dropdown_item(ui, self.numbers, "Stroke numbers").clicked() {
                    self.numbers = !self.numbers;
                }
            },
        );
        if button(
            ui,
            rect(p + vec2(width + 8., 239.), width, 32.),
            "Loop",
            self.looping.then_some(Icon::Check),
            Outline,
        ) {
            self.looping = !self.looping;
        }
    }
}

// Prefer the space behind the starting point, then try nearby angles and radii.
fn number_center(square: Rect, start: Pos2, direction: egui::Vec2, used: &[Pos2]) -> Pos2 {
    let bounds = square.shrink(12.);
    for radius in [17., 31., 46.] {
        for step in [
            0., 1., -1., 2., -2., 3., -3., 4., -4., 5., -5., 6., -6., 7., -7., 8.,
        ] {
            let angle = direction.angle() + step * std::f32::consts::FRAC_PI_8;
            let point = start + egui::Vec2::angled(angle) * radius;
            if bounds.contains(point) && used.iter().all(|p| p.distance(point) >= 22.) {
                return point;
            }
        }
    }
    bounds.clamp(start)
}

fn partial_path(path: &[Pos2], fraction: f32) -> Vec<Pos2> {
    let mut left = path_length(path) * fraction;
    let mut points = vec![path[0]];
    for pair in path.windows(2) {
        let len = pair[0].distance(pair[1]);
        if left < len {
            points.push(pair[0].lerp(pair[1], left / len));
            break;
        }
        left -= len;
        points.push(pair[1]);
    }
    points
}

impl App {
    pub(super) fn open_strokes(&mut self, ch: char) {
        if let Some(paths) = stroke_order(ch) {
            self.open(Dialog::Strokes(Preview::new(
                ch,
                paths(),
                self.library.animations,
            )));
        }
    }

    pub(super) fn stroke_button(&mut self, ui: &mut Ui, r: Rect, ch: char) {
        if stroke_order(ch).is_some() {
            if button(ui, r, "Stroke order", Some(Icon::Pen), Outline) {
                self.open_strokes(ch);
            }
        } else {
            fit(ui, r, "No stroke preview", font(14.), MUTED);
        }
    }

    pub(super) fn stroke_dialog(
        &mut self,
        ctx: &Context,
        mut preview: Preview,
        progress: f32,
    ) -> egui::LayerId {
        let frame = Frame::new().fill(WHITE).inner_margin(22).corner_radius(16);
        let modal =
            dialogs::animated_modal(ctx, Id::unique("stroke order"), frame, progress, |ui| {
                preview.body(ui)
            });
        if !modal.inner && !modal.should_close() {
            self.dialog = Some(Dialog::Strokes(preview));
        } else if let Some(charts) = preview.return_to {
            self.open(Dialog::Charts(*charts));
            ctx.request_repaint();
        }
        modal.response.layer_id
    }
}

impl Preview {
    pub(super) fn body(&mut self, ui: &mut Ui) -> bool {
        if self.playing {
            ui.ctx().request_repaint();
        }
        let side = (ui.ctx().content_rect().height() - 190.).clamp(280., 350.);
        ui.set_width(side + 276.);
        let head = row(ui, 38.);
        text(
            ui,
            head.left_center(),
            &format!("Stroke order  ·  {}", self.ch),
            bold(23.),
            INK,
        );
        let forms = variants(self.ch);
        if !forms.is_empty() {
            let label = head.right_center() - vec2(250., 0.);
            text(ui, label, "Form", bold(14.), MUTED);
            let mut picker = ui.new_child(
                UiBuilder::new()
                    .max_rect(rect(label + vec2(46., -16.), 148., 32.))
                    .layout(egui::Layout::left_to_right(egui::Align::Center)),
            );
            picker.style_mut().override_font_id = Some(font(16.));
            picker.spacing_mut().interact_size.y = 32.;
            let menu_width = picker.available_width();
            let caption = self.form;
            dropdown(
                &mut picker,
                "stroke form",
                |combo| combo.width(menu_width).truncate().selected_text(caption),
                |ui| {
                    if dropdown_item(ui, self.form == "Default", "Default").clicked() {
                        self.select_form(
                            "Default",
                            crate::handwriting::curve_offset(self.ch).unwrap(),
                        );
                    }
                    for &(_, label, offset) in forms {
                        if dropdown_item(ui, self.form == label, label).clicked() {
                            self.select_form(label, offset);
                        }
                    }
                },
            );
        }
        let close = button(
            ui,
            rect(head.right_top() - vec2(36., 0.), 36., 36.),
            "",
            Some(Icon::Close),
            Plain,
        );
        ui.add_space(14.);
        let area = row(ui, side);
        self.advance(ui.input(|i| i.time));
        let square = rect(area.min, side, side);
        if let Some(practice) = &mut self.practice
            && let Some(target) = self.paths.get(practice.completed)
        {
            practice.input(ui, square, target);
        }
        let panel = rect(area.right_center() - vec2(250., 136.), 250., 272.);
        self.controls(ui, panel);
        self.draw(ui, square);
        ui.add_space(12.);
        let foot = row(ui, 22.);
        text(
            ui,
            foot.left_center(),
            "KanjiVG · Ulrich Apel · CC BY-SA 3.0",
            font(13.),
            MUTED,
        );
        if self.practice.is_none() {
            fit(
                ui,
                rect(foot.left_top() + vec2(212., 0.), foot.width() - 348., 22.),
                "Space to play or pause   ·   ← → to step",
                font(13.),
                MUTED,
            );
            if button(
                ui,
                rect(foot.right_center() - vec2(125., 16.), 125., 32.),
                "Practice",
                Some(Icon::Pen),
                Primary,
            ) {
                self.playing = false;
                self.practice = Some(Practice::default());
            }
        }
        close
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stroke_numbers_fit_near_a_shared_start_at_the_edge() {
        let square = Rect::from_min_size(Pos2::ZERO, vec2(280., 280.));
        let start = pos2(3., 4.);
        let mut centers = Vec::new();
        for _ in 0..3 {
            let center = number_center(square, start, vec2(-1., 0.), &centers);
            assert!(square.shrink(10.).contains(center));
            assert!(centers.iter().all(|other| center.distance(*other) >= 22.));
            centers.push(center);
        }
    }

    #[test]
    fn long_stroke_hints_follow_distance_around_corners() {
        let path = [pos2(10., 10.), pos2(82., 10.), pos2(82., 82.)];
        assert_eq!(hint_fraction(&path, 2.), 0.5);
        assert_eq!(hint_fraction(&path, 4.1), 1.);
        assert_eq!(hint_fraction(&path[..2], 1.), 0.5);
        assert_eq!(hint_fraction(&[path[0], pos2(20., 10.)], 0.64), 0.5);
    }

    #[test]
    fn practice_checks_shape_and_direction() {
        let target = [pos2(10., 10.), pos2(70., 10.), pos2(70., 60.)];
        assert!(follows(
            &[pos2(11., 11.), pos2(68., 12.), pos2(71., 57.)],
            &target
        ));
        assert!(!follows(&[target[2], target[1], target[0]], &target));
        assert!(!follows(&[target[0], target[2]], &target));
        assert!(!follows(&target[..1], &target));
    }

    #[test]
    fn stroke_variants_decode_and_reset_playback() {
        for &(ch, label, offset) in VARIANTS {
            assert!(stroke_order(ch).is_some(), "{ch}");
            let paths = sample_paths(offset);
            assert!(
                !paths.is_empty() && paths.iter().all(|p| p.len() >= 2),
                "{ch} {label}"
            );
        }
        let mut preview = Preview::new('主', stroke_order('主').unwrap()(), false);
        let original = preview.paths.clone();
        preview.position = 3.;
        let &(_, label, offset) = variants('主').iter().find(|v| v.1 == "VtLst").unwrap();
        preview.select_form(label, offset);
        assert_ne!(preview.paths, original);
        assert_eq!(preview.position, 0.);
        preview.select_form("Default", crate::handwriting::curve_offset('主').unwrap());
        assert_eq!(preview.paths, original);
        assert!(variants('あ').is_empty());
    }

    #[test]
    fn preview_curves_keep_subpixel_precision_and_direction() {
        let strokes = stroke_order('永').unwrap()();
        let first = &strokes[0];
        assert_eq!(first[0], pos2(45.5, 13.25));
        assert_eq!(*first.last().unwrap(), pos2(56.25, 22.25));
        // Compare the entire first arc with the original cubic, including
        // interpolated positions between samples.
        for i in 0..=100 {
            let t = i as f32 / 100.;
            let s = 1. - t;
            let expected = pos2(
                45.5 * s * s * s
                    + 3. * 50.62 * s * s * t
                    + 3. * 54.12 * s * t * t
                    + 56.25 * t * t * t,
                13.25 * s * s * s
                    + 3. * 15.65 * s * s * t
                    + 3. * 19. * s * t * t
                    + 22.25 * t * t * t,
            );
            let at = (first.len() - 1) as f32 * t;
            let j = (at as usize).min(first.len() - 2);
            assert!(
                first[j]
                    .lerp(first[j + 1], at - j as f32)
                    .distance(expected)
                    < 0.015
            );
        }
    }

    #[test]
    fn preview_covers_all_recognizer_strokes() {
        let mut bytes = include_bytes!(concat!(env!("OUT_DIR"), "/strokes.bin")).as_slice();
        for row in crate::handwriting::CURVE_INDEX {
            assert_eq!(row[..4], bytes[..4]);
            let ch = char::from_u32(u32::from_le_bytes(row[..4].try_into().unwrap())).unwrap();
            let paths = stroke_order(ch).unwrap()();
            assert_eq!(paths.len(), usize::from(bytes[4]), "{ch}");
            bytes = &bytes[5..];
            for path in paths {
                let n = usize::from(bytes[0]);
                let distance = |p: Pos2, i: usize| {
                    p.distance(pos2(bytes[1 + 2 * i] as f32, bytes[2 + 2 * i] as f32))
                };
                assert!(distance(path[0], 0) < 0.72, "{ch}");
                assert!(distance(*path.last().unwrap(), n - 1) < 0.72, "{ch}");
                bytes = &bytes[1 + 2 * n..];
            }
        }
        assert!(bytes.is_empty());
    }

    #[test]
    fn playback_slows_long_strokes_and_carries_time_across_strokes() {
        let short = vec![pos2(5., 5.), pos2(15., 5.)];
        let long = vec![pos2(5., 5.), pos2(101., 5.)];
        let mut preview = Preview::new('二', vec![short, long], true);
        preview.position = 0.9;
        preview.advance(0.);
        preview.advance(0.1);
        assert!((preview.position - 1.0075).abs() < 0.001);
        preview.speed = 2.;
        preview.advance(0.2);
        assert!((preview.position - 1.1075).abs() < 0.001);
    }

    #[test]
    fn steps_pause_and_playback_respects_speed_and_loop() {
        assert!(stroke_order('A').is_none());
        let mut preview = Preview::sample();
        assert_eq!(preview.paths.len(), 5);
        preview.step(false);
        assert_eq!(preview.position, 3.);
        preview.step(true);
        assert_eq!(preview.position, 4.);
        preview.advance(1.);
        preview.advance(1.1);
        assert_eq!(preview.position, 4.);
        preview.speed = 2.;
        preview.playing = true;
        preview.advance(1.185);
        assert!(preview.position > 4. && preview.position <= 4.201);
        for i in 0..20 {
            preview.advance(1.285 + i as f64 / 10.);
        }
        assert_eq!(preview.position, 5.);
        assert!(!preview.playing);
        preview.playing = true;
        preview.looping = true;
        preview.advance(3.285);
        assert!(preview.position < 1. && preview.playing);
    }

    #[test]
    fn paths_interpolate_by_distance() {
        let path = [pos2(0., 0.), pos2(0., 0.), pos2(0., 1.), pos2(3., 1.)];
        assert_eq!(partial_path(&path, 0.5).last(), Some(&pos2(1., 1.)));
        assert_eq!(partial_path(&path, 1.), path);
        let strokes = stroke_order('十').unwrap()();
        assert_eq!(strokes.len(), 2);
        assert!(strokes[0].first().unwrap().x < strokes[0].last().unwrap().x);
        assert!(strokes[1].first().unwrap().y < strokes[1].last().unwrap().y);
    }
}
