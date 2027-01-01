use super::*;
use crate::quiz::Question;

pub(super) enum Action {
    None,
    Skip,
    Play,
    Pick(usize),
    Grade(bool),
    Checked(bool),
    Open(Box<Word>),
    Strokes(char),
    RecognitionFailed,
}

const NAVY: Color32 = rgb(31, 62, 81);
const MINT: Color32 = rgb(228, 244, 236);
const GOLD: Color32 = rgb(255, 218, 158);

pub(super) fn pressed(ui: &Ui, key: Key) -> bool {
    ui.input(|i| {
        i.events.iter().any(|e| {
            matches!(e,
                egui::Event::Key { key: k, pressed: true, repeat: false, modifiers, .. }
                if *k == key && modifiers.is_none()
            )
        })
    })
}

pub(super) fn compact(ui: &Ui) -> bool {
    ui.ctx().content_rect().height() < 710.
}

pub(super) fn centered(ui: &Ui, r: Rect, label: &str, f: egui::FontId, color: Color32) {
    let width = ui
        .painter()
        .layout_no_wrap(label.into(), f.clone(), color)
        .size()
        .x;
    fit(
        ui,
        r.shrink2(vec2(((r.width() - width) / 2.).max(0.), 0.)),
        label,
        f,
        color,
    );
}

// Overlapping rows of concentric half-circles form a seigaiha border.
fn waves(ui: &Ui, r: Rect, dark: bool) {
    let p = ui
        .painter()
        .with_clip_rect(r.shrink(1.).intersect(ui.clip_rect()));
    let (base, line, sun) = if dark {
        (NAVY, rgb(68, 109, 126), rgb(239, 111, 76))
    } else {
        (WHITE, rgb(211, 228, 230), rgb(249, 181, 149))
    };
    let radius = (r.width() / 34.).min(r.height() / 3.95).min(35.);
    let origin = r.right_bottom() - vec2(radius * 3.7, radius * 2.45);
    p.circle_filled(origin, radius * 1.03, sun);
    for (x, y, w) in [(-2.4, -0.28, 1.85), (-2.0, -0.05, 1.0), (0.35, 0.22, 1.9)] {
        p.rect_filled(
            rect(origin + vec2(x, y) * radius, w * radius, 3.),
            2,
            if dark { GOLD } else { base },
        );
    }
    for side in [-1., 1.] {
        if dark && side < 0. {
            continue;
        }
        let corner = if side < 0. {
            r.left_bottom()
        } else {
            r.right_bottom()
        };
        for row in 0..4 {
            let count = if side < 0. {
                row + 1
            } else if dark {
                row + 3
            } else {
                row + 2
            };
            for col in 0..count {
                let at = corner
                    - vec2(
                        side * (2 * col + row % 2) as f32,
                        (3 - row) as f32 * 0.48 - 0.12,
                    ) * radius;
                p.circle_filled(at, radius, base);
                for ring in 1..=4 {
                    p.circle_stroke(at, radius * ring as f32 / 4., Stroke::new(1.25, line));
                }
            }
        }
    }
    // Trim the waves to the rounded lower corners.
    ui.painter()
        .rect_stroke(r, 14, Stroke::new(7., BG), StrokeKind::Outside);
    if !dark {
        ui.painter()
            .rect_stroke(r, 14, Stroke::new(1., LINE), StrokeKind::Inside);
    }
}

fn banner(ui: &Ui, r: Rect) {
    ui.painter().rect_filled(r, 14, NAVY);
    waves(ui, r, true);
}

pub(super) fn prompt_card(ui: &Ui, r: Rect) {
    panel(ui, r);
    waves(ui, r, false);
}

pub(super) fn skill_icon(ui: &Ui, option: Skill, symbol: Pos2, color: Color32) {
    let glyph = |s| center(ui, symbol, s, jp(19.), color);
    match option {
        Skill::Handwriting => icon(ui, Icon::Pen, symbol, 19., color),
        Skill::Listening | Skill::SentenceListening => icon(ui, Icon::Speaker, symbol, 20., color),
        Skill::Reconstruction => icon(ui, Icon::Shuffle, symbol, 19., color),
        Skill::Meaning | Skill::Comprehension => icon(ui, Icon::Book, symbol, 19., color),
        Skill::KanjiMeaning => glyph("意"),
        Skill::KanjiReading => glyph("音"),
        Skill::Recognition => glyph("字"),
        Skill::Context => glyph("語"),
        Skill::ContextReading => glyph("読"),
        Skill::Dictation => glyph("書"),
        Skill::Reading => glyph("あ"),
    }
}

fn skill_group(ui: &mut Ui, skill: &mut Skill) {
    let tabs = row(ui, 42.);
    ui.painter().rect_filled(tabs, 10, rgb(237, 237, 232));
    for (sentences, label) in [(false, "Words & kanji"), (true, "Sentences")] {
        let w = tabs.width() * 0.5;
        let tab = rect(
            tabs.min + vec2(if sentences { w } else { 0. }, 0.),
            w,
            tabs.height(),
        )
        .shrink(3.);
        let res = hit(ui, tab);
        if res.clicked() && skill.is_sentence() != sentences {
            *skill = if sentences {
                Skill::Comprehension
            } else {
                Skill::Meaning
            };
        }
        let active = skill.is_sentence() == sentences;
        if active {
            ui.painter().rect_filled(tab, 8, WHITE);
        }
        center(
            ui,
            tab.center(),
            label,
            bold(15.),
            if active {
                INK
            } else {
                hover_color(&res, MUTED, RED)
            },
        );
    }
    let group = if skill.is_sentence() {
        Skill::SENTENCES.as_slice()
    } else {
        Skill::BASIC.as_slice()
    };
    ui.add_space(10.);
    for &option in group {
        let r = row(ui, if compact(ui) { 34. } else { 47. });
        let res = hit(ui, r);
        if res.clicked() {
            *skill = option;
        }
        let active = *skill == option;
        let color = if active {
            RED
        } else {
            hover_color(&res, MUTED, RED)
        };
        ui.painter().rect(
            r,
            10,
            if active {
                PALE
            } else {
                hover_color(&res, WHITE, PALE)
            },
            Stroke::new(1., if active { RED } else { LINE }),
            StrokeKind::Inside,
        );
        let symbol = r.left_center() + vec2(26., 0.);
        skill_icon(ui, option, symbol, color);
        text(
            ui,
            symbol + vec2(24., 0.),
            option.label(),
            bold(16.),
            if active { RED } else { INK },
        );
        if active {
            icon(ui, Icon::Check, r.right_center() - vec2(23., 0.), 18., RED);
        }
        ui.add_space(if compact(ui) { 4. } else { 6. });
    }
}

impl App {
    fn quiz_lists(&mut self, ui: &mut Ui) {
        let hero = row(ui, if compact(ui) { 78. } else { 118. });
        banner(ui, hero);
        let p = hero.left_center() + vec2(30., 0.);
        text(
            ui,
            p - vec2(0., 16.),
            "Quiz practice",
            title(if compact(ui) { 24. } else { 31. }),
            WHITE,
        );
        fit(
            ui,
            rect(p + vec2(0., 1.), hero.width() * 0.58, 36.),
            &format!(
                "{} quizzes completed    ·    {} of {} answers correct",
                self.library.quizzes, self.library.correct, self.library.answered
            ),
            bold(16.),
            GOLD,
        );
        ui.add_space(if compact(ui) { 8. } else { 22. });
        let head = row(ui, 34.);
        let width = (head.width() * 0.38).max(282.);
        let gap = 24.;
        text(ui, head.left_center(), "Choose a skill", bold(21.), INK);
        text(
            ui,
            head.left_center() + vec2(width + gap, 0.),
            "Choose a list to practice",
            bold(21.),
            INK,
        );
        ui.add_space(12.);
        ui.horizontal_top(|ui| {
            ui.vertical(|ui| {
                ui.set_width(width);
                skill_group(ui, &mut self.skill);
            });
            ui.add_space(gap);
            ui.vertical(|ui| {
                ui.set_width(head.width() - width - gap);
                self.list_cards(ui, true);
            });
        });
    }
}

fn header(ui: &mut Ui, quiz: &Quiz) -> bool {
    let top = row(ui, 36.);
    if button(
        ui,
        rect(top.min, 115., 36.),
        "Quiz lists",
        Some(Icon::Back),
        Plain,
    ) {
        return true;
    }
    let n = quiz.questions.len();
    let score = quiz.score();
    fit(
        ui,
        rect(top.min + vec2(132., 0.), top.width() - 380., 36.),
        &quiz.name,
        bold(19.),
        INK,
    );
    let tally = rect(top.right_top() - vec2(230., -2.), 116., 32.);
    ui.painter().rect_filled(tally, 16, MINT);
    icon(
        ui,
        Icon::Check,
        tally.left_center() + vec2(18., 0.),
        16.,
        GREEN,
    );
    fit(
        ui,
        rect(tally.min + vec2(33., 0.), 78., 32.),
        &format!("{score} correct"),
        bold(15.),
        GREEN,
    );
    ui.painter().text(
        top.right_center(),
        egui::Align2::RIGHT_CENTER,
        format!("{} / {n}", (quiz.index + 1).min(n)),
        bold(17.),
        INK,
    );
    ui.add_space(if compact(ui) { 5. } else { 12. });
    let track = row(ui, 7.);
    let step = track.width() / n as f32;
    let duration = if quiz.index == 0 || ui.ctx().global_style().animation_time == 0. {
        0.
    } else {
        0.28
    };
    let progress = ui.ctx().animate_value_with_time(
        Id::unique("quiz progress"),
        (quiz.index + 1).min(n) as f32 / n as f32,
        duration,
    );
    if step >= 12. {
        for (i, q) in quiz.questions.iter().enumerate() {
            let fill = match q.pick {
                Some(pick) if pick == q.answer => GREEN,
                Some(_) => RED,
                None if i == quiz.index => {
                    LINE.lerp_to_gamma(NAVY, (progress * n as f32 - i as f32).clamp(0., 1.))
                }
                None => LINE,
            };
            ui.painter().rect_filled(
                rect(
                    track.min + vec2(i as f32 * step, 0.),
                    step - 4.,
                    track.height(),
                ),
                4,
                fill,
            );
        }
    } else {
        ui.painter().rect_filled(track, 4, LINE);
        ui.painter().rect_filled(
            rect(track.min, progress * track.width(), track.height()),
            4,
            NAVY,
        );
    }
    ui.add_space(if compact(ui) { 10. } else { 18. });
    false
}

fn summary(ui: &mut Ui, quiz: &Quiz) {
    let score = quiz.score();
    let n = quiz.questions.len();
    let r = row(ui, 178.);
    banner(ui, r);
    let c = r.left_center() + vec2(93., 0.);
    let ratio = score as f32 / n as f32;
    ui.painter()
        .circle_stroke(c, 59., Stroke::new(8., rgb(63, 93, 107)));
    if score > 0 {
        let arc = (0..=96)
            .map(|i| {
                let t = (ratio * i as f32 / 96. - 0.25) * std::f32::consts::TAU;
                c + vec2(t.cos(), t.sin()) * 59.
            })
            .collect();
        ui.painter()
            .add(egui::Shape::line(arc, Stroke::new(8., GOLD)));
    }
    center(ui, c, &format!("{:.0}%", 100. * ratio), bold(28.), WHITE);
    text(ui, c + vec2(94., -22.), "Quiz complete", title(29.), WHITE);
    let mut result = format!("{score} of {n} correct");
    if quiz.skipped > 0 {
        result.push_str(&format!("   ·   {} skipped", quiz.skipped));
    }
    fit(
        ui,
        rect(c + vec2(94., 4.), r.width() - 448., 42.),
        &result,
        bold(19.),
        GOLD,
    );
    ui.add_space(20.);
}

fn choices(ui: &mut Ui, q: &Question, keyboard: bool, enabled: bool) -> Action {
    let mut action = Action::None;
    let picked = q.pick.is_some();
    let gap = 14.;
    let compact = compact(ui);
    let w = (ui.available_width() - gap) * 0.5;
    let face = if q.skill == Skill::Recognition {
        jp(32.)
    } else {
        font(19.)
    };
    let galleys: Vec<_> = q
        .choices
        .iter()
        .map(|label| {
            ui.painter().layout(
                label.clone(),
                face.clone(),
                if enabled || picked { INK } else { MUTED },
                w - 105.,
            )
        })
        .collect();
    for (y, pair) in galleys.chunks(2).enumerate() {
        ui.add_space(if compact { 10. } else { gap });
        let height = pair
            .iter()
            .map(|g| g.size().y + 20.)
            .fold(if compact { 60. } else { 87. }, f32::max);
        let band = row(ui, height);
        for (x, galley) in pair.iter().enumerate() {
            let idx = 2 * y + x;
            let r = rect(band.min + vec2((w + gap) * x as f32, 0.), w, height);
            let response = (!picked && enabled).then(|| hit(ui, r));
            let good = picked && idx == q.answer;
            let bad = q.pick == Some(idx) && !good;
            let (fill, border, key_bg, key_fg) = if good {
                (MINT, GREEN, GREEN, WHITE)
            } else if bad {
                (PALE, RED, RED, WHITE)
            } else if let Some(res) = &response {
                (
                    hover_color(res, WHITE, rgb(255, 249, 245)),
                    hover_color(res, LINE, RED),
                    hover_color(res, rgb(237, 242, 245), RED),
                    hover_color(res, NAVY, WHITE),
                )
            } else {
                (WHITE, LINE, BG, MUTED)
            };
            if response.is_some() {
                ui.painter()
                    .rect_filled(r.translate(vec2(0., 3.)), 13, rgb(235, 235, 230));
            }
            ui.painter().rect(
                r,
                13,
                fill,
                Stroke::new(if good || bad { 2. } else { 1. }, border),
                StrokeKind::Inside,
            );
            let keycap = Rect::from_center_size(r.left_center() + vec2(35., 0.), vec2(34., 34.));
            ui.painter().rect_filled(keycap, 9, key_bg);
            center(
                ui,
                keycap.center(),
                &(idx + 1).to_string(),
                bold(17.),
                key_fg,
            );
            ui.painter().galley(
                r.left_center() + vec2(66., -galley.size().y / 2.),
                galley.clone(),
                INK,
            );
            if good || bad {
                icon(
                    ui,
                    if good { Icon::Check } else { Icon::Close },
                    r.right_center() - vec2(24., 0.),
                    22.,
                    border,
                );
            }
            let key = [Key::Num1, Key::Num2, Key::Num3, Key::Num4][idx];
            if response.is_some_and(|res| res.clicked() || keyboard && pressed(ui, key)) {
                action = Action::Pick(idx);
            }
        }
    }
    ui.add_space(if compact { 9. } else { 16. });
    action
}

fn multiple_choice(
    ui: &mut Ui,
    q: &Question,
    pending: Option<&audio::Pending>,
    keyboard: bool,
) -> Action {
    let r = row(ui, if compact(ui) { 164. } else { 214. });
    prompt_card(ui, r);
    let p = r.center_top() + vec2(0., (r.height() - 170.) / 2.);
    let mut action = Action::None;
    let middle = |y: f32, h: f32| rect(p + vec2(-r.width() * 0.31, y), r.width() * 0.62, h);
    if q.pick.is_some() {
        let res = hit(ui, r).on_hover_text("Open word page");
        if res.clicked() {
            return Action::Open(Box::new(q.word.clone()));
        }
        center(ui, p + vec2(0., 22.), q.skill.label(), bold(16.), RED);
        furigana(
            ui,
            middle(32., 94.),
            &q.word.term,
            &q.word.reading,
            35.,
            INK,
            FuriganaLayout::Centered,
        );
        let explanation = if q.skill.is_kanji() {
            q.explanation()
        } else {
            q.word.meanings[0].clone()
        };
        centered(ui, middle(124., 37.), &explanation, bold(17.), NAVY);
    } else {
        center(ui, p + vec2(0., 27.), q.prompt(), bold(18.), RED);
        match q.skill {
            Skill::Listening => {
                let label = match q.playback {
                    Playback::Waiting if pending.is_some_and(audio::Pending::is_playing) => {
                        "Playing…"
                    }
                    Playback::Waiting => "Loading…",
                    Playback::Heard => "Replay",
                    Playback::Failed => "Try again",
                    Playback::Idle => "Play audio",
                };
                let play = button(
                    ui,
                    rect(p + vec2(-93., 62.), 186., 50.),
                    label,
                    Some(Icon::Speaker),
                    Primary,
                );
                if play || keyboard && pressed(ui, Key::Space) {
                    action = Action::Play;
                }
                let hint = if q.playback == Playback::Failed {
                    "Audio unavailable. Retry or check TTS layers in Settings."
                } else if q.playback == Playback::Waiting {
                    "Space or click to stop"
                } else {
                    "Space to play or replay"
                };
                center(ui, p + vec2(0., 144.), hint, font(14.), MUTED);
                if button(
                    ui,
                    rect(r.right_top() + vec2(-107., 13.), 90., 36.),
                    "Skip",
                    Some(Icon::Next),
                    Plain,
                ) {
                    action = Action::Skip;
                }
            }

            Skill::Meaning => {
                furigana(
                    ui,
                    middle(45., 118.),
                    &q.word.term,
                    &q.word.reading,
                    48.,
                    INK,
                    FuriganaLayout::Centered,
                );
            }
            Skill::Reading => {
                centered(ui, middle(41., 87.), &q.word.term, jp(45.), INK);
                centered(ui, middle(124., 35.), &q.word.meanings[0], font(17.), MUTED);
            }
            Skill::Recognition => centered(ui, middle(46., 105.), &q.clue(), bold(29.), INK),
            _ => center(ui, p + vec2(0., 96.), &q.clue(), jp(64.), INK),
        }
    }
    let enabled = q.skill != Skill::Listening || q.playback == Playback::Heard;
    let pick = choices(ui, q, keyboard, enabled);
    if matches!(action, Action::None) {
        pick
    } else {
        action
    }
}

fn hint(ui: &mut Ui, q: &Question) {
    let r = row(ui, 35.);
    let value = if q.skill == Skill::Listening && q.playback != Playback::Heard {
        "Play the audio first. Skipping leaves your progress unchanged.".into()
    } else {
        let prefix = if q.skill == Skill::KanjiReading {
            "A dot marks the kana after a kanji.    "
        } else {
            ""
        };
        format!(
            "{prefix}1–{} to answer     ·     Space or Enter to continue",
            q.choices.len()
        )
    };
    centered(ui, r, &value, font(15.), MUTED);
}

impl App {
    pub(super) fn quiz_page(&mut self, ui: &mut Ui) {
        let Some(quiz) = &mut self.quiz else {
            self.quiz_lists(ui);
            return;
        };
        if header(ui, quiz) {
            self.quiz = None;
            self.quiz_pad = None;
            return;
        }
        let n = quiz.questions.len();
        if quiz.index == n {
            summary(ui, quiz);
            let score = quiz.score();
            let p = row(ui, 45.).center_top();
            if button(
                ui,
                rect(
                    p + vec2(if score < n { -256. } else { -169. }, 0.),
                    162.,
                    45.,
                ),
                "Practice again",
                None,
                Outline,
            ) {
                quiz.retry(false);
                return;
            }
            if score < n
                && button(
                    ui,
                    rect(p + vec2(-81., 0.), 162., 45.),
                    "Retry missed",
                    None,
                    Outline,
                )
            {
                quiz.retry(true);
                return;
            }
            if button(
                ui,
                rect(p + vec2(if score < n { 94. } else { 7. }, 0.), 162., 45.),
                "Dashboard",
                Some(Icon::Dashboard),
                Primary,
            ) {
                self.quiz = None;
                self.go(Page::Dashboard);
                return;
            }
            if score < n {
                ui.add_space(22.);
                let label = row(ui, 30.);
                text(
                    ui,
                    label.left_center(),
                    "Review missed cards",
                    bold(19.),
                    INK,
                );
            }
            for q in quiz.questions.iter().filter(|q| q.pick != Some(q.answer)) {
                ui.add_space(12.);
                let r = row(ui, 72.);
                panel(ui, r);
                if hit(ui, r).on_hover_text("Open word page").clicked() {
                    let word = q.word.clone();
                    self.show_word(word);
                    return;
                }
                text(
                    ui,
                    r.left_center() + vec2(20., 0.),
                    q.skill.label(),
                    bold(15.),
                    MUTED,
                );
                fit(
                    ui,
                    rect(r.min + vec2(182., 0.), r.width() - 202., 72.),
                    &q.explanation(),
                    font(17.),
                    INK,
                );
            }
            return;
        }

        let q = &mut quiz.questions[quiz.index];
        let keyboard = self.dialog.is_none() && !ui.ctx().egui_wants_keyboard_input();
        let picked = q.pick.is_some();
        let previous = self.library.automatic_check;
        let action = if q.exercise.is_some() {
            super::sentence_quiz::show(
                ui,
                q,
                &mut self.sentence_links,
                self.pronunciation.as_ref(),
                self.library.tts_layers,
                keyboard,
                &mut self.library.automatic_check,
            )
        } else if q.skill == Skill::Handwriting {
            self.quiz_pad
                .get_or_insert_with(|| Box::new(handwriting::Writing::new(ui.ctx())))
                .show(
                    ui,
                    q,
                    &self.library.handwriting,
                    keyboard,
                    self.dialog.is_none(),
                )
        } else {
            multiple_choice(ui, q, self.pronunciation.as_ref(), keyboard)
        };
        let skip = matches!(action, Action::Skip);
        let checked = matches!(action, Action::Checked(_));
        let clicked = match action {
            Action::None | Action::Skip => None,
            Action::RecognitionFailed => {
                self.quiz_pad = None;
                self.notify("Recognition unavailable. Try again or skip without grading.");
                return;
            }
            Action::Pick(index) => Some(index),
            Action::Grade(good) | Action::Checked(good) => Some(usize::from(good)),
            Action::Open(word) => {
                self.show_word(*word);
                return;
            }
            Action::Strokes(ch) => {
                if let Some(paths) = strokes::stroke_order(ch) {
                    self.open(Dialog::Strokes(strokes::Preview::new(
                        ch,
                        paths(),
                        self.library.animations,
                    )));
                }
                return;
            }
            Action::Play => {
                if q.playback == Playback::Waiting {
                    if let Some(pending) = self.pronunciation.take() {
                        pending.stop();
                    }
                    q.playback = Playback::Idle;
                    return;
                }
                if let Some(pending) = self.pronunciation.take() {
                    pending.stop();
                }
                q.playback = Playback::Waiting;
                let utterance = if let Some(ex) = &q.exercise {
                    audio::Utterance::Sentence(ex.example.ja.clone())
                } else {
                    audio::Utterance::Word {
                        term: q.word.term.clone(),
                        reading: crate::quiz::spoken(&q.word).to_owned(),
                    }
                };
                self.audio_cache_stats = None;
                self.pronunciation = Some(audio::play(
                    self.path.with_file_name("audio-cache"),
                    utterance,
                    self.library.tts_layers,
                    ui.ctx().clone(),
                ));
                ui.ctx().request_repaint();
                None
            }
        };
        let mut save = previous != self.library.automatic_check;
        if let Some(pick) = clicked {
            q.pick = Some(pick);
            let now = chrono::Local::now();
            let correction = (checked && pick != q.answer).then(|| {
                crate::learning::Correction::new(self.library.learning.get(q.skill, &q.id), now)
            });
            q.feedback = match self
                .library
                .learning
                .answer(q.skill, &q.id, pick == q.answer, now)
            {
                Ok(when) => {
                    quiz.correction = correction;
                    format!("Next review {when}")
                }
                Err(_) => "Unable to schedule review".into(),
            };
            save = true;
            ui.ctx().request_repaint();
        }

        if skip {
            self.quiz_pad = None;
            quiz.questions.remove(quiz.index);
            quiz.skipped += 1;
            if quiz.questions.is_empty() {
                self.quiz = None;
                self.go(Page::Dashboard);
                self.notify("Skipped without changing your progress");
                return;
            }
        } else if picked && let Some(choice) = q.pick {
            let good = choice == q.answer;
            let amend = quiz.correction.is_some();
            let prefix = if good {
                "Correct!"
            } else if amend {
                "No match"
            } else {
                "Missed"
            };
            let bottom = row(ui, 68.);
            let color = if good { GREEN } else { RED };
            ui.painter()
                .rect_filled(bottom, 12, if good { MINT } else { PALE });
            let badge = bottom.left_center() + vec2(32., 0.);
            ui.painter().circle_filled(badge, 16., color);
            icon(
                ui,
                if good { Icon::Check } else { Icon::Close },
                badge,
                18.,
                WHITE,
            );
            let width = bottom.width() - if amend { 440. } else { 250. };
            fit(
                ui,
                rect(bottom.min + vec2(60., 7.), width, 27.),
                prefix,
                bold(18.),
                color,
            );
            fit(
                ui,
                rect(bottom.min + vec2(60., 33.), width, 26.),
                &q.feedback,
                font(15.),
                INK,
            );
            if amend
                && button(
                    ui,
                    rect(bottom.right_center() - vec2(374., 22.), 184., 44.),
                    "Count as correct",
                    Some(Icon::Check),
                    Outline,
                )
                && let Some(correction) = quiz.correction.take()
            {
                match correction.accept(&mut self.library.learning, q.skill, &q.id) {
                    Ok(when) => {
                        q.pick = Some(q.answer);
                        q.feedback = format!("Next review {when}");
                        save = true;
                        ui.ctx().request_repaint();
                    }
                    Err(_) => q.feedback = "Unable to reschedule review".into(),
                }
            }

            let next = rect(bottom.right_center() - vec2(178., 26.), 166., 52.);
            let label = if quiz.index + 1 == n {
                "See results"
            } else {
                "Next question"
            };
            let advance = hit(ui, next);
            ui.painter()
                .rect_filled(next, 9, hover_color(&advance, RED, rgb(173, 52, 36)));
            center(ui, next.center() - vec2(0., 10.), label, bold(16.), WHITE);
            center(
                ui,
                next.center() + vec2(0., 11.),
                "Space or Enter",
                font(13.),
                WHITE,
            );
            if advance.clicked() || keyboard && (pressed(ui, Key::Space) || pressed(ui, Key::Enter))
            {
                quiz.correction = None;
                self.quiz_pad = None;
                quiz.index += 1;
                ui.ctx().request_repaint();
            }
        } else if !q.choices.is_empty() {
            hint(ui, q);
        }
        if quiz.index == quiz.questions.len() {
            self.library.quizzes += 1;
            self.library.correct += quiz.score() as u32;
            self.library.answered += quiz.questions.len() as u32;
            save = true;
        }
        if save {
            self.save();
        }
    }
}
