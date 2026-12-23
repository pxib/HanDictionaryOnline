use super::*;

fn count(n: usize) -> String {
    if n == 1 {
        "1 word".to_owned()
    } else {
        format!("{n} words")
    }
}

impl App {
    pub(super) fn results(&mut self, ui: &mut Ui) {
        let head = row(ui, 38.);
        if button(
            ui,
            rect(head.min, 94., 36.),
            "Back",
            Some(Icon::Back),
            Plain,
        ) {
            self.clear();
            return;
        }
        fit(
            ui,
            rect(head.min + vec2(110., 0.), head.width() - 380., 38.),
            &format!("Results for “{}”", self.searched),
            bold(21.),
            INK,
        );
        if self.lookup.mode != search::Mode::Words {
            self.search_results(ui, head);
            return;
        }
        let status = ui.painter().text(
            head.right_center(),
            egui::Align2::RIGHT_CENTER,
            &self.source,
            font(14.),
            MUTED,
        );
        if self.pending.is_some() && self.library.animations {
            let spinner =
                Rect::from_center_size(status.left_center() - vec2(15., 0.), vec2(16., 16.));
            egui::Spinner::new().color(RED).paint_at(ui, spinner);
        }
        ui.add_space(16.);
        if self.show_word_breakdown() {
            self.breakdown(ui);
            if self.results.is_empty() {
                let area = row(ui, 42.);
                if button(ui, area, "Find example sentences", None, Outline) {
                    self.lookup.mode = search::Mode::Sentences;
                    self.query = self.searched.clone();
                    self.search(ui.ctx());
                }
                return;
            }
        }
        if self.results.is_empty() {
            let r = row(ui, 150.);
            panel(ui, r);
            center(
                ui,
                r.center() - vec2(0., 15.),
                if self.pending.is_some() {
                    "Looking up your word…"
                } else {
                    "No matches found"
                },
                bold(21.),
                INK,
            );
            if self.pending.is_none() {
                center(
                    ui,
                    r.center() + vec2(0., 20.),
                    "Try a different spelling, a shorter word, or a saved search.",
                    font(16.),
                    MUTED,
                );
            }
        }
        if !self.results.is_empty() {
            let fade = entrance(
                ui.ctx(),
                "result fade",
                std::mem::take(&mut self.new_results),
                0.14,
            );
            ui.multiply_opacity(0.25 + 0.75 * fade);
        }
        let surface = dictionary::inflection_surface(&self.searched);
        let query = dictionary::normalize(&self.searched);
        let verified = self
            .results
            .iter()
            .any(|word| dictionary::verified_match(word, &surface));
        let (primary, other): (Vec<_>, Vec<_>) = (0..self.results.len()).partition(|&i| {
            let word = &self.results[i];
            !verified
                || dictionary::verified_match(word, &surface)
                || dictionary::exact_match(word, &query)
                || dictionary::exact_match(word, &surface)
        });
        for i in primary {
            ui.push_id(i, |ui| self.word_row(ui, i, None));
        }
        if !other.is_empty() {
            let heading = format!(
                "{} Other results ({})",
                if self.other_results_open {
                    "▾"
                } else {
                    "▸"
                },
                other.len()
            );
            let area = row(ui, 42.);
            if button(ui, area, &heading, None, Outline) {
                self.other_results_open = !self.other_results_open;
            }
            ui.add_space(12.);
            if self.other_results_open {
                for i in other {
                    ui.push_id(i, |ui| self.word_row(ui, i, None));
                }
            }
        }
    }

    fn word_row(&mut self, ui: &mut Ui, index: usize, list: Option<usize>) {
        let word = match list {
            Some(i) => &self.library.lists[i].words[index],
            None => &self.results[index],
        };
        let location = list.map(|i| (i, index));
        if list.is_none()
            && let Some(found) = &word.inflection
            && !found.analyses.is_empty()
        {
            let mut word = word.clone();
            word.prioritize_meanings(&self.searched);
            let found = word.inflection.as_ref().unwrap();
            Frame::new()
                .fill(WHITE)
                .stroke(Stroke::new(1., LINE))
                .corner_radius(14)
                .shadow(egui::epaint::Shadow {
                    offset: [0, 2],
                    blur: 0,
                    spread: 0,
                    color: Color32::from_black_alpha(5),
                })
                .show(ui, |ui| {
                    let r = row(ui, 115.);
                    if ui.is_rect_visible(r) {
                        self.word_row_content(ui, r, &word, location);
                    }
                    let divider = ui.next_widget_position();
                    let width = ui.available_width();
                    Frame::new()
                        .fill(PALE)
                        .corner_radius(egui::CornerRadius {
                            nw: 0,
                            ne: 0,
                            sw: 13,
                            se: 13,
                        })
                        .inner_margin(egui::Margin::symmetric(22, 12))
                        .show(ui, |ui| inflection_breakdown_content(ui, found));
                    line(ui, divider, divider + vec2(width, 0.));
                });
        } else {
            let r = row(ui, 115.);
            if ui.is_rect_visible(r) {
                let mut word = word.clone();
                if list.is_none() {
                    word.prioritize_meanings(&self.searched);
                }
                panel(ui, r);
                self.word_row_content(ui, r, &word, location);
            }
        }
        ui.add_space(12.);
    }

    fn word_row_content(
        &mut self,
        ui: &mut Ui,
        r: Rect,
        word: &Word,
        location: Option<(usize, usize)>,
    ) {
        let action_width = if location.is_some() { 105. } else { 165. };
        let content = rect(r.min, r.width() - action_width, r.height());
        let response = hit(ui, content);
        let p = r.min + vec2(22., 0.);
        let term = rect(p + vec2(0., 8.), r.width() * 0.24, 99.);
        furigana(
            ui,
            term,
            &word.term,
            &word.reading,
            30.,
            hover_color(&response, INK, RED),
            if location.is_none() {
                FuriganaLayout::Headword
            } else {
                FuriganaLayout::Left
            },
        );
        let x = term.right() + 20.;
        let width = content.right() - x;
        let kind = if word.kind.is_empty() {
            "Meaning"
        } else {
            &word.kind
        };
        fit(
            ui,
            rect(pos2(x, r.top() + 19.), width, 27.),
            kind,
            bold(14.),
            GREEN,
        );
        fit(
            ui,
            rect(pos2(x, r.top() + 47.), width, 33.),
            &word.meanings[0],
            font(17.),
            INK,
        );
        let mut details = Vec::new();
        if word.meanings.len() > 1 {
            details.push(format!("+ {} more", word.meanings.len() - 1));
        }
        if location.is_some() {
            let now = chrono::Local::now();
            for target in Target::collect(std::iter::once(word))
                .iter()
                .filter(|t| t.skill == self.skill)
            {
                if let Some(card) = target.progress(&self.library.learning) {
                    let status = if card.ready(now) {
                        "due now".into()
                    } else if card.retry_at.is_some() {
                        "retry soon".into()
                    } else {
                        format!("due {}", card.due.format("%b %-d"))
                    };
                    let label = if self.skill.is_kanji() {
                        target.name()
                    } else {
                        self.skill.label()
                    };
                    let level = if card.mastered() {
                        "mastered"
                    } else if card.weak() {
                        "weak"
                    } else {
                        "learning"
                    };
                    details.push(format!("{label}  ·  {level}  ·  {status}"));
                }
            }
        }
        if !details.is_empty() {
            fit(
                ui,
                rect(pos2(x, r.bottom() - 36.), width, 30.),
                &details.join("     "),
                font(13.),
                MUTED,
            );
        }
        if response.clicked() {
            self.show_word(word.clone());
        }
        if let Some((i, n)) = location {
            if button(
                ui,
                rect(r.right_center() - vec2(98., 19.), 38., 38.),
                "",
                Some(Icon::Pen),
                Plain,
            ) {
                self.open(Dialog::Manual(i, Some(n)));
            }
            if button(
                ui,
                rect(r.right_center() - vec2(55., 19.), 38., 38.),
                "",
                Some(Icon::Trash),
                Plain,
            ) {
                self.open(Dialog::Remove(i, n));
            }
        } else {
            self.add_button(ui, r.right_center() - vec2(145., 18.), word);
        }
    }

    pub(super) fn list_row(&self, ui: &mut Ui, r: Rect, i: usize, quiz: bool) -> bool {
        let list = &self.library.lists[i];
        let response = hit(ui, r.shrink(3.));
        ui.painter().rect_filled(
            r.shrink(5.),
            10,
            hover_color(&response, Color32::TRANSPARENT, BG),
        );
        let (kanji, bg, fg) = match list.name.as_str() {
            "Everyday Japanese" => ("日", rgb(251, 233, 224), rgb(176, 68, 41)),
            "Food & drink" => ("食", rgb(225, 239, 228), rgb(45, 110, 86)),
            "Travel essentials" => ("旅", rgb(227, 237, 248), rgb(48, 87, 137)),
            _ => ("語", rgb(238, 233, 248), rgb(105, 81, 143)),
        };
        let tile = Rect::from_center_size(r.left_center() + vec2(44., 0.), vec2(48., 48.));
        ui.painter().rect_filled(tile, 10, bg);
        center(ui, tile.center(), kanji, jp(26.), fg);
        let pos = r.left_center() + vec2(85., 0.);
        fit(
            ui,
            rect(pos - vec2(0., 27.), r.width() - 128., 28.),
            &list.name,
            bold(17.),
            INK,
        );
        text(
            ui,
            pos + vec2(0., 14.),
            &count(list.words.len()),
            font(14.5),
            MUTED,
        );
        icon(
            ui,
            if quiz { Icon::Quiz } else { Icon::Next },
            r.right_center() - vec2(27., 0.),
            if quiz { 22. } else { 17. },
            MUTED,
        );
        response.clicked()
    }

    pub(super) fn lists(&mut self, ui: &mut Ui, quiz: bool) {
        let head = row(ui, 46.);
        text(
            ui,
            head.left_center(),
            if quiz {
                "Choose a list to practice"
            } else {
                "My lists"
            },
            title(29.),
            INK,
        );
        if quiz {
            self.skill_picker(ui, head);
        }
        if !quiz
            && button(
                ui,
                rect(head.right_top() - vec2(134., 0.), 134., 44.),
                "New list",
                Some(Icon::Plus),
                Primary,
            )
        {
            self.open(Dialog::Name(None, None));
        }
        let sub = row(ui, 38.);
        let caption = if quiz {
            format!(
                "{} quizzes completed     ·     {} of {} answers correct",
                self.library.quizzes, self.library.correct, self.library.answered
            )
        } else {
            format!(
                "{} saved on this device",
                count(self.library.lists.iter().map(|l| l.words.len()).sum())
            )
        };
        text(ui, sub.left_center(), &caption, font(16.), MUTED);
        ui.add_space(16.);
        if self.library.lists.iter().all(|l| l.words.is_empty()) && quiz {
            let r = row(ui, 100.);
            panel(ui, r);
            text(
                ui,
                r.left_center() + vec2(24., 0.),
                "Add words to a list to start a quiz.",
                font(17.),
                INK,
            );
            if button(
                ui,
                rect(r.right_center() - vec2(176., 21.), 150., 42.),
                "Open my lists",
                None,
                Outline,
            ) {
                self.go(Page::Lists);
            }
        }
        for i in 0..self.library.lists.len() {
            if quiz && self.library.lists[i].words.is_empty() {
                continue;
            }
            let r = row(ui, 90.);
            if ui.is_rect_visible(r) {
                panel(ui, r);
                if self.list_row(ui, r, i, quiz) {
                    if quiz {
                        self.start(i);
                    } else {
                        self.go(Page::List(i));
                    }
                }
            } else {
                ui.skip_ahead_auto_ids(1);
            }
            ui.add_space(12.);
        }
    }

    pub(super) fn list(&mut self, ui: &mut Ui, i: usize) {
        let top = row(ui, 36.);
        if button(
            ui,
            rect(top.min, 105., 34.),
            "My lists",
            Some(Icon::Back),
            Plain,
        ) {
            self.go(Page::Lists);
            return;
        }
        if button(
            ui,
            rect(top.right_top() - vec2(227., 0.), 112., 34.),
            "Rename",
            Some(Icon::Pen),
            Plain,
        ) {
            self.open(Dialog::Name(Some(i), None));
        }
        if button(
            ui,
            rect(top.right_top() - vec2(110., 0.), 110., 34.),
            "Delete list",
            Some(Icon::Trash),
            Plain,
        ) {
            self.open(Dialog::Delete(i));
        }
        ui.add_space(12.);
        let head = row(ui, 46.);
        fit(
            ui,
            rect(head.min, head.width() - 325., 46.),
            &self.library.lists[i].name,
            title(28.),
            INK,
        );
        if button(
            ui,
            rect(head.right_top() - vec2(290., 0.), 135., 44.),
            "Add word",
            Some(Icon::Plus),
            Outline,
        ) {
            self.open(Dialog::Manual(i, None));
        }
        if button(
            ui,
            rect(head.right_top() - vec2(143., 0.), 143., 44.),
            "Start quiz",
            Some(Icon::Quiz),
            Primary,
        ) {
            if self.library.lists[i].words.is_empty() {
                self.notify("Add a word to start a quiz");
            } else {
                self.start(i);
                return;
            }
        }
        ui.add_space(20.);
        let bar = row(ui, 42.);
        self.skill_picker(ui, bar);
        edit(
            ui,
            rect(bar.min, 320., 42.),
            "filter",
            &mut self.filter,
            "Filter words in this list",
        );
        text(
            ui,
            bar.left_center() + vec2(340., 0.),
            &count(self.library.lists[i].words.len()),
            font(15.),
            MUTED,
        );
        ui.add_space(20.);
        let query = self.filter.trim().to_lowercase();
        let mut shown = 0;
        for n in 0..self.library.lists[i].words.len() {
            let w = &self.library.lists[i].words[n];
            if !query.is_empty() && !w.matches(&query) {
                continue;
            }
            shown += 1;
            ui.push_id(n, |ui| self.word_row(ui, n, Some(i)));
        }
        if shown == 0 {
            let r = row(ui, 125.);
            panel(ui, r);
            center(
                ui,
                r.center(),
                if query.is_empty() {
                    "Add a word here or save one from the dictionary."
                } else {
                    "No matching words in this list."
                },
                font(17.),
                MUTED,
            );
        }
    }
    fn skill_picker(&mut self, ui: &mut Ui, r: Rect) {
        ui.scope_builder(
            UiBuilder::new().max_rect(rect(r.right_center() - vec2(212., 18.), 212., 36.)),
            |ui| {
                ui.style_mut().override_font_id = Some(font(16.));
                ui.spacing_mut().interact_size.y = 34.;
                egui::ComboBox::from_id_salt("list exercise")
                    .selected_text(self.skill.label())
                    .width(211.)
                    .show_ui(ui, |ui| {
                        for skill in Skill::BASIC.into_iter().chain(Skill::SENTENCES) {
                            ui.selectable_value(&mut self.skill, skill, skill.label());
                        }
                    });
            },
        );
    }

    pub(super) fn start(&mut self, i: usize) {
        use rand::seq::SliceRandom;
        let list = &self.library.lists[i];
        let pool = if self.skill.is_sentence() {
            self.examples.pool(&self.library, Some(i))
        } else {
            Target::collect(list.words.iter())
        };
        let mut selected: Vec<_> = pool.iter().filter(|t| t.skill == self.skill).collect();
        selected.shuffle(&mut rand::rng());
        if self.skill.is_sentence() {
            let now = chrono::Local::now();
            selected.sort_by_cached_key(|t| {
                crate::sentences::difficulty(t, &self.library.learning, now)
            });
            if selected.is_empty() {
                self.notify("No matching examples. Pin a sentence from a word in this list.");
                return;
            }
        }
        let quiz = Quiz::build(
            format!("{}   ·   {}", list.name, self.skill.label()),
            &selected,
            &pool,
        );
        self.begin(quiz);
    }

    pub(super) fn quiz_page(&mut self, ui: &mut Ui) {
        let Some(quiz) = &mut self.quiz else {
            self.lists(ui, true);
            return;
        };
        let top = row(ui, 38.);
        if button(
            ui,
            rect(top.min, 130., 36.),
            "Quiz lists",
            Some(Icon::Back),
            Plain,
        ) {
            self.quiz = None;
            return;
        }
        let n = quiz.questions.len();
        fit(
            ui,
            rect(top.min + vec2(155., 0.), top.width() - 265., 38.),
            &quiz.name,
            bold(19.),
            INK,
        );
        ui.painter().text(
            top.right_center(),
            egui::Align2::RIGHT_CENTER,
            format!("{} / {n}", (quiz.index + 1).min(n)),
            bold(16.),
            MUTED,
        );
        ui.add_space(12.);
        let progress = row(ui, 6.);
        let target = quiz.index as f32 / n.max(1) as f32;
        let duration = if quiz.index == 0 || ui.ctx().global_style().animation_time == 0. {
            0.
        } else {
            0.3
        };
        // The quiz scroll area's ID changes with each question.
        let fraction =
            ui.ctx()
                .animate_value_with_time(Id::unique("quiz progress"), target, duration);
        ui.painter().rect_filled(progress, 3, LINE);
        if fraction > 0. {
            ui.painter()
                .rect_filled(rect(progress.min, progress.width() * fraction, 6.), 3, RED);
        }
        ui.add_space(22.);
        if quiz.index == n {
            let score = quiz.score();
            let r = row(ui, 210.);
            panel(ui, r);
            let p = r.center_top();
            center(ui, p + vec2(0., 46.), "Quiz complete", title(27.), INK);
            let mut result = format!("{score} of {n} correct");
            if quiz.skipped > 0 {
                result.push_str(&format!("   ·   {} skipped", quiz.skipped));
            }
            center(ui, p + vec2(0., 96.), &result, bold(23.), GREEN);
            if button(
                ui,
                rect(
                    p + vec2(if score < n { -256. } else { -169. }, 139.),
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
                    rect(p + vec2(-81., 139.), 162., 45.),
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
                rect(p + vec2(if score < n { 94. } else { 7. }, 139.), 162., 45.),
                "Dashboard",
                Some(Icon::Dashboard),
                Primary,
            ) {
                self.quiz = None;
                self.go(Page::Dashboard);
                return;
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
        let listening = q.skill == Skill::Listening;
        let enabled = !listening || q.playback == Playback::Heard;
        let mut skip = false;
        let mut clicked = None;
        let mut checked = false;
        let previous = self.library.automatic_check;
        let sentence = q.exercise.is_some();
        if sentence {
            use super::sentence_quiz::Action;
            match super::sentence_quiz::show(
                ui,
                q,
                &mut self.sentence_links,
                self.pronunciation.as_ref(),
                self.library.tts_layers,
                keyboard,
                &mut self.library.automatic_check,
            ) {
                Action::None => (),
                Action::Grade(good) => clicked = Some(usize::from(good)),
                Action::Checked(good) => {
                    checked = true;
                    clicked = Some(usize::from(good));
                }
                Action::Skip => skip = true,
                Action::Open(word) => {
                    self.show_word(*word);
                    return;
                }
                Action::Play => {
                    q.playback = Playback::Waiting;
                    self.pronunciation = Some(audio::play(
                        self.path.with_file_name("audio-cache"),
                        audio::Utterance::Sentence(q.exercise.as_ref().unwrap().example.ja.clone()),
                        self.library.tts_layers,
                        ui.ctx().clone(),
                    ));
                    ui.ctx().request_repaint();
                }
            }
        } else {
            let r = row(ui, 179.);
            panel(ui, r);
            let p = r.center_top();
            if picked {
                if hit(ui, r).on_hover_text("Open word page").clicked() {
                    let word = q.word.clone();
                    self.show_word(word);
                    return;
                }
                center(ui, p + vec2(0., 27.), q.skill.label(), bold(16.), MUTED);
                furigana(
                    ui,
                    rect(r.min + vec2(20., 38.), r.width() - 40., 88.),
                    &q.word.term,
                    &q.word.reading,
                    34.,
                    INK,
                    FuriganaLayout::Centered,
                );
                let explanation = if q.skill.is_kanji() {
                    q.explanation()
                } else {
                    q.word.meanings[0].clone()
                };
                let area = rect(r.min + vec2(24., 125.), r.width() - 48., 42.);
                let width = ui
                    .painter()
                    .layout_no_wrap(explanation.clone(), font(16.), GREEN)
                    .size()
                    .x;
                fit(
                    ui,
                    area.shrink2(vec2(((area.width() - width) * 0.5).max(0.), 0.)),
                    &explanation,
                    font(16.),
                    GREEN,
                );
            } else {
                center(ui, p + vec2(0., 31.), q.prompt(), bold(16.), MUTED);
                match q.skill {
                    Skill::Listening => {
                        let label = match q.playback {
                            Playback::Waiting
                                if self
                                    .pronunciation
                                    .as_ref()
                                    .is_some_and(audio::Pending::is_playing) =>
                            {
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
                        if (play || keyboard && ui.input(|i| i.key_pressed(Key::Space)))
                            && self.pronunciation.is_none()
                        {
                            q.playback = Playback::Waiting;
                            self.pronunciation = Some(audio::play(
                                self.path.with_file_name("audio-cache"),
                                audio::Utterance::Word {
                                    term: q.word.term.clone(),
                                    reading: crate::quiz::spoken(&q.word).to_owned(),
                                },
                                self.library.tts_layers,
                                ui.ctx().clone(),
                            ));
                            ui.ctx().request_repaint();
                        }
                        let hint = if q.playback == Playback::Failed {
                            "Audio unavailable. Retry or check TTS layers in Settings."
                        } else {
                            "Space to play or replay"
                        };
                        center(ui, p + vec2(0., 144.), hint, font(14.), MUTED);
                        skip = button(
                            ui,
                            rect(r.right_top() + vec2(-107., 13.), 90., 36.),
                            "Skip",
                            Some(Icon::Next),
                            Plain,
                        );
                    }
                    Skill::Meaning => {
                        furigana(
                            ui,
                            rect(r.min + vec2(20., 52.), r.width() - 40., 110.),
                            &q.word.term,
                            &q.word.reading,
                            44.,
                            INK,
                            FuriganaLayout::Centered,
                        );
                    }
                    Skill::Reading => {
                        furigana(
                            ui,
                            rect(r.min + vec2(20., 43.), r.width() - 40., 85.),
                            &q.word.term,
                            "",
                            40.,
                            INK,
                            FuriganaLayout::Centered,
                        );
                        let w = ui
                            .painter()
                            .layout_no_wrap(q.word.meanings[0].clone(), font(16.), MUTED)
                            .size()
                            .x
                            .min(r.width() - 42.);
                        fit(
                            ui,
                            rect(p + vec2(-w / 2., 127.), w, 36.),
                            &q.word.meanings[0],
                            font(16.),
                            MUTED,
                        );
                    }
                    _ => {
                        let clue = q.clue();
                        if q.skill == Skill::Recognition {
                            let w = ui
                                .painter()
                                .layout_no_wrap(clue.clone(), bold(27.), INK)
                                .size()
                                .x
                                .min(r.width() - 42.);
                            fit(
                                ui,
                                rect(p + vec2(-w / 2., 48.), w, 106.),
                                &clue,
                                bold(27.),
                                INK,
                            );
                        } else {
                            center(ui, p + vec2(0., 98.), &clue, jp(55.), INK);
                        }
                    }
                }
            }
            ui.add_space(20.);
            for (idx, label) in q.choices.iter().enumerate() {
                let galley = ui.painter().layout(
                    label.clone(),
                    if q.skill == Skill::Recognition {
                        jp(25.)
                    } else {
                        font(17.)
                    },
                    if enabled || picked { INK } else { MUTED },
                    ui.available_width() - 112.,
                );
                let r = row(ui, (galley.size().y + 24.).max(57.));
                let response = if !picked && enabled {
                    Some(hit(ui, r))
                } else {
                    None
                };
                let good = picked && idx == q.answer;
                let bad = q.pick == Some(idx) && !good;
                let border = if good {
                    GREEN
                } else if bad {
                    RED
                } else if let Some(response) = &response {
                    hover_color(response, LINE, RED)
                } else {
                    LINE
                };
                ui.painter().rect(
                    r,
                    10,
                    if good {
                        rgb(229, 244, 235)
                    } else if bad {
                        PALE
                    } else {
                        WHITE
                    },
                    Stroke::new(1., border),
                    StrokeKind::Inside,
                );
                text(
                    ui,
                    r.left_center() + vec2(20., 0.),
                    &(idx + 1).to_string(),
                    bold(16.),
                    MUTED,
                );
                let h = galley.size().y;
                ui.painter()
                    .galley(r.left_center() + vec2(53., -h / 2.), galley, INK);
                if good || bad {
                    icon(
                        ui,
                        if good { Icon::Check } else { Icon::Close },
                        r.right_center() - vec2(26., 0.),
                        22.,
                        border,
                    );
                }
                let key = [Key::Num1, Key::Num2, Key::Num3, Key::Num4][idx];
                if !picked
                    && enabled
                    && (response.is_some_and(|r| r.clicked())
                        || keyboard && ui.input(|i| i.key_pressed(key)))
                {
                    clicked = Some(idx);
                }
                ui.add_space(10.);
            }
        }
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
        let bottom = row(ui, 46.);
        if skip {
            quiz.questions.remove(quiz.index);
            quiz.skipped += 1;
            if quiz.questions.is_empty() {
                self.quiz = None;
                self.go(Page::Dashboard);
                self.notify("Skipped without changing your progress");
                return;
            }
        } else if let Some(choice) = q.pick {
            let good = choice == q.answer;
            let amend = quiz.correction.is_some();
            let prefix = if good {
                "Correct!"
            } else if amend {
                "No match"
            } else {
                "Missed"
            };
            fit(
                ui,
                rect(
                    bottom.min,
                    bottom.width() - if amend { 380. } else { 185. },
                    46.,
                ),
                &format!("{prefix}    ·    {}", q.feedback),
                bold(16.),
                if good { GREEN } else { RED },
            );
            if amend
                && button(
                    ui,
                    rect(bottom.right_top() - vec2(366., 0.), 184., 44.),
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
            if button(
                ui,
                rect(bottom.right_top() - vec2(170., 0.), 170., 44.),
                if quiz.index + 1 == n {
                    "See results"
                } else {
                    "Next question"
                },
                None,
                Primary,
            ) || (keyboard && picked && ui.input(|i| i.key_pressed(Key::Enter)))
            {
                quiz.correction = None;
                quiz.index += 1;
            }
        } else if !sentence {
            let hint = if listening && !enabled {
                "Play the audio first. Skipped questions do not affect progress."
            } else if q.skill == Skill::KanjiReading {
                "A dot marks the kana after a kanji. Use keys 1–4 to answer."
            } else {
                "Use keys 1–4 to answer and Enter to continue."
            };
            text(ui, bottom.left_center(), hint, font(14.), MUTED);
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
