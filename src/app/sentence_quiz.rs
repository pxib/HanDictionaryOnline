use super::*;
use crate::{
    quiz::Question,
    sentences::{Exercise, normalize},
};

use super::quiz_view::Action;

pub(super) fn check_toggle(ui: &mut Ui, area: Rect, enabled: &mut bool) -> bool {
    check_box(ui, area, enabled, "Automatic check", 16.)
        .on_hover_text("Grade submitted sentence answers using the saved references. You can accept another valid answer.")
        .changed()
}

fn english(text: &str) -> String {
    use unicode_normalization::UnicodeNormalization;
    text.nfkc()
        .flat_map(char::to_lowercase)
        .filter(|c| !matches!(c, '\'' | '’' | '‘'))
        .map(|c| if c.is_alphanumeric() { c } else { ' ' })
        .collect::<String>()
        .split_whitespace()
        .collect::<Vec<_>>()
        .join(" ")
}

fn matches_answer(
    skill: Skill,
    word: &Word,
    ex: &Exercise,
    links: &sentence_links::SentenceLinks,
) -> bool {
    let response = ex.input.trim();
    match skill {
        Skill::Comprehension | Skill::SentenceListening => {
            let input = english(response);
            !input.is_empty()
                && ex
                    .example
                    .translations
                    .iter()
                    .any(|[s, _]| english(s) == input)
        }
        Skill::Context => [&word.term, &word.reading]
            .iter()
            .any(|s| !s.is_empty() && normalize(s) == normalize(response)),
        Skill::ContextReading => {
            let answer = normalize(response);
            normalize(&word.reading) == answer
                || links
                    .reading_for(&ex.example.ja, &word.term)
                    .is_some_and(|reading| normalize(reading) == answer)
        }
        Skill::Dictation => links.matches_transcript(&ex.example.ja, response),
        Skill::Reconstruction => normalize(&ex.example.ja) == normalize(&ex.assembled()),
        _ => unreachable!("word and kanji questions use multiple choice"),
    }
}

fn paragraph(ui: &mut Ui, value: &str, face: egui::FontId, color: Color32) {
    let galley = ui
        .painter()
        .layout(value.to_owned(), face, color, ui.available_width());
    let r = row(ui, galley.size().y);
    ui.painter().galley(r.min, galley, color);
}

fn tiles(ui: &mut Ui, ex: &mut Exercise) {
    let value = ex.assembled();
    let r = row(ui, 56.);
    ui.painter().rect_filled(r, 9, BG);
    fit(
        ui,
        r.shrink2(vec2(14., 0.)),
        if value.is_empty() {
            "Choose the first piece below"
        } else {
            &value
        },
        font(20.),
        INK,
    );
    ui.add_space(14.);
    let mut r = row(ui, 44.);
    let mut x = r.left();
    for (i, tile) in ex.tiles.iter().enumerate() {
        let width = (ui
            .painter()
            .layout_no_wrap(tile.clone(), font(18.), INK)
            .size()
            .x
            + 32.)
            .min(r.width());
        if x + width > r.right() {
            ui.add_space(8.);
            r = row(ui, 44.);
            x = r.left();
        }
        let card = rect(pos2(x, r.top()), width, 44.);
        if ex.order.contains(&i) {
            ui.painter().rect_filled(card, 8, BG);
        } else {
            let response = hit(ui, card);
            ui.painter().rect(
                card,
                8,
                WHITE,
                Stroke::new(1., hover_color(&response, LINE, RED)),
                StrokeKind::Inside,
            );
            fit(ui, card.shrink2(vec2(14., 0.)), tile, font(18.), INK);
            if response.clicked() {
                ex.order.push(i);
            }
        }
        x += width + 8.;
    }
    ui.add_space(8.);
    let controls = row(ui, 34.);
    if button(
        ui,
        rect(controls.min, 89., 34.),
        "Undo",
        Some(Icon::Back),
        Plain,
    ) {
        ex.order.pop();
    }
    if button(
        ui,
        rect(controls.min + vec2(94., 0.), 85., 34.),
        "Reset",
        None,
        Plain,
    ) {
        ex.order.clear();
    }
}

pub(super) fn show(
    ui: &mut Ui,
    q: &mut Question,
    links: &mut sentence_links::SentenceLinks,
    pending: Option<&audio::Pending>,
    layers: audio::TtsLayers,
    keyboard: bool,
    automatic: &mut bool,
) -> Action {
    let prompt = q.prompt();
    let ex = q.exercise.as_mut().unwrap();
    let heard = q.playback == Playback::Heard;
    let audio_only = matches!(q.skill, Skill::SentenceListening | Skill::Dictation);
    let show_answer = ex.revealed;
    let mut action = Action::None;
    let mut entered = false;
    Frame::new()
        .fill(WHITE)
        .stroke(Stroke::new(1., LINE))
        .corner_radius(14)
        .inner_margin(24)
        .show(ui, |ui| {
            ui.set_width(ui.available_width());
            let head = row(ui, 35.);
            text(ui, head.left_center(), q.skill.label(), bold(17.), RED);
            if !show_answer {
                check_toggle(
                    ui,
                    rect(head.right_top() - vec2(277., 0.), 180., 34.),
                    automatic,
                );
            }
            if q.pick.is_none()
                && button(
                    ui,
                    rect(head.right_top() - vec2(88., 0.), 88., 34.),
                    "Skip",
                    Some(Icon::Next),
                    Plain,
                )
            {
                action = Action::Skip;
            }
            ui.add_space(12.);
            if !show_answer {
                paragraph(ui, prompt, bold(21.), INK);
                ui.add_space(20.);
                let ja = &ex.example.ja;
                match q.skill {
                    Skill::Context => paragraph(
                        ui,
                        &ja.replacen(&q.word.term, "【　　　】", 1),
                        jp(26.),
                        INK,
                    ),
                    Skill::ContextReading => paragraph(
                        ui,
                        &ja.replacen(&q.word.term, &format!("【{}】", q.word.term), 1),
                        jp(26.),
                        INK,
                    ),
                    Skill::Comprehension => {
                        if ex.readings {
                            let layout = links.layout(ui, ja, jp(26.), ui.available_width(), None);
                            let area = row(ui, layout.size.y);
                            links.paint_prompt(ui, &layout, area);
                        } else {
                            paragraph(ui, ja, jp(26.), INK);
                        }
                        if crate::reference::available() {
                            ui.add_space(8.);
                            let line = row(ui, 34.);
                            if button(
                                ui,
                                rect(line.min, 150., 34.),
                                if ex.readings {
                                    "Hide furigana"
                                } else {
                                    "Show furigana"
                                },
                                None,
                                Outline,
                            ) {
                                ex.readings = !ex.readings;
                            }
                        }
                    }
                    _ => {}
                }
                if matches!(
                    q.skill,
                    Skill::Context | Skill::ContextReading | Skill::Reconstruction
                ) {
                    ui.add_space(10.);
                    paragraph(ui, &ex.example.translations[0][0], font(18.), MUTED);
                }
                if q.skill == Skill::Reconstruction {
                    ui.add_space(18.);
                    tiles(ui, ex);
                }
            } else {
                let layout = links.layout(
                    ui,
                    &ex.example.ja,
                    jp(24.),
                    ui.available_width(),
                    Some(&q.word),
                );
                let r = row(ui, layout.size.y);
                if let Some(word) = links.paint(ui, r.min, &layout, r) {
                    action = Action::Open(Box::new(word));
                }
                ui.add_space(10.);
                for [translation, credit] in &ex.example.translations {
                    paragraph(ui, translation, font(18.), INK);
                    ui.add_space(3.);
                    paragraph(ui, credit, font(12.5), MUTED);
                    ui.add_space(7.);
                }
                if matches!(q.skill, Skill::Context | Skill::ContextReading) {
                    let reading = if q.word.reading.is_empty() {
                        String::new()
                    } else {
                        format!("    {}", q.word.reading)
                    };
                    paragraph(ui, &format!("{}{}", q.word.term, reading), bold(19.), GREEN);
                }
            }

            if audio_only || show_answer {
                ui.add_space(10.);
                let bar = row(ui, 45.);
                if layers == audio::TtsLayers::JishoOnly {
                    fit(
                        ui,
                        bar,
                        "Sentence audio needs Edge or Windows TTS. Change TTS layers in Settings.",
                        font(15.),
                        MUTED,
                    );
                } else {
                    let label = match q.playback {
                        Playback::Waiting if pending.is_some_and(audio::Pending::is_playing) => {
                            "Playing…"
                        }
                        Playback::Waiting => "Loading…",
                        Playback::Heard => "Replay",
                        Playback::Failed => "Try again",
                        Playback::Idle => "Play audio",
                    };
                    if button(
                        ui,
                        rect(bar.min, 158., 44.),
                        label,
                        Some(Icon::Speaker),
                        if audio_only && !show_answer {
                            Primary
                        } else {
                            Outline
                        },
                    ) || q.pick.is_none()
                        && keyboard
                        && super::quiz_view::pressed(ui, Key::Space)
                    {
                        action = Action::Play;
                    }
                    let hint = if q.playback == Playback::Failed {
                        "Audio unavailable. Retry or skip without grading."
                    } else if q.playback == Playback::Waiting {
                        "Space or click to stop."
                    } else if q.pick.is_some() {
                        ""
                    } else {
                        "Space to play or replay"
                    };
                    fit(
                        ui,
                        rect(bar.min + vec2(176., 0.), bar.width() - 176., 45.),
                        hint,
                        font(14.),
                        MUTED,
                    );
                }
            }
            if !show_answer && q.skill != Skill::Reconstruction {
                ui.add_space(20.);
                let hint = match q.skill {
                    Skill::Context => "Enter the missing word in Japanese",
                    Skill::ContextReading => "Enter the reading in kana",
                    Skill::Dictation => "Type the Japanese sentence",
                    _ if *automatic => "Type an English translation",
                    _ => "Think of a translation or type one here",
                };
                let r = row(ui, 52.);
                ui.painter()
                    .rect(r, 9, BG, Stroke::new(1., LINE), StrokeKind::Inside);
                let editor = ui.place(
                    r.shrink2(vec2(13., 5.)),
                    TextEdit::singleline(&mut ex.input)
                        .hint_text(hint)
                        .font(font(18.))
                        .frame(Frame::NONE)
                        .char_limit(500)
                        .align(egui::Align2::LEFT_CENTER),
                );
                entered = editor.lost_focus() && ui.input(|i| i.key_pressed(Key::Enter));
            }
            if show_answer {
                let response = if q.skill == Skill::Reconstruction {
                    ex.assembled()
                } else {
                    ex.input.trim().to_string()
                };
                if !response.is_empty() {
                    ui.add_space(14.);
                    let exact = matches_answer(q.skill, &q.word, ex, links);
                    paragraph(
                        ui,
                        if exact {
                            "Your answer matches"
                        } else {
                            "Your answer"
                        },
                        bold(14.),
                        if exact { GREEN } else { MUTED },
                    );
                    paragraph(ui, &response, font(18.), INK);
                }
            }
        });
    ui.add_space(16.);
    if q.pick.is_none() && matches!(action, Action::None) {
        let r = row(ui, 46.);
        if show_answer {
            fit(
                ui,
                rect(r.min, r.width() - 274., 46.),
                "Compare with the example. Other valid answers count.",
                font(15.),
                MUTED,
            );
            for (good, x, label, key) in [
                (false, 264., "1   Again", Key::Num1),
                (true, 126., "2   Got it", Key::Num2),
            ] {
                if button(
                    ui,
                    rect(r.right_top() - vec2(x, 0.), 126., 44.),
                    label,
                    None,
                    if good { Primary } else { Outline },
                ) || keyboard && ui.input(|i| i.key_pressed(key))
                {
                    action = Action::Grade(good);
                }
            }
        } else if audio_only && !heard {
            text(
                ui,
                r.left_center(),
                "Play the sentence before checking your answer.",
                font(15.),
                MUTED,
            );
        } else if *automatic {
            let ready = q.skill != Skill::Dictation || links.prepare(ui.ctx(), &ex.example.ja);
            let complete = if q.skill == Skill::Reconstruction {
                ex.order.len() == ex.tiles.len()
            } else {
                ex.input.chars().any(char::is_alphanumeric)
            };
            let hint = if !ready {
                "Checking readings…"
            } else if q.skill == Skill::Reconstruction {
                "Use all the pieces to check the sentence."
            } else {
                "Press Enter or choose Check answer."
            };
            fit(
                ui,
                rect(r.min, r.width() - 326., 46.),
                hint,
                font(15.),
                MUTED,
            );
            let give_up = button(
                ui,
                rect(r.right_top() - vec2(310., 0.), 126., 44.),
                "I don’t know",
                None,
                Plain,
            );
            let submit = rect(r.right_top() - vec2(174., 0.), 174., 44.);
            let check = if ready && complete {
                button(ui, submit, "Check answer", None, Primary)
                    || entered
                    || (keyboard && ui.input(|i| i.key_pressed(Key::Enter)))
            } else {
                ui.painter().rect_filled(submit, 8, LINE);
                center(ui, submit.center(), "Check answer", bold(16.), MUTED);
                false
            };
            if check || give_up {
                ex.revealed = true;
                action = Action::Checked(check && matches_answer(q.skill, &q.word, ex, links));
            }
        } else {
            fit(
                ui,
                rect(r.min, r.width() - 190., 46.),
                "Recall first, then check your answer.",
                font(15.),
                MUTED,
            );
            if button(
                ui,
                rect(r.right_top() - vec2(174., 0.), 174., 44.),
                "Show answer",
                None,
                Primary,
            ) {
                ex.revealed = true;
                ui.ctx().request_repaint();
            }
        }
    }
    action
}
