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
            let mut w = self.results[i].clone();
            w.prioritize_meanings(&self.searched);
            ui.push_id(i, |ui| self.word_row(ui, &w, None));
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
                    let mut w = self.results[i].clone();
                    w.prioritize_meanings(&self.searched);
                    ui.push_id(i, |ui| self.word_row(ui, &w, None));
                }
            }
        }
    }

    fn word_row(&mut self, ui: &mut Ui, word: &Word, location: Option<(usize, usize)>) {
        if location.is_none()
            && let Some(found) = &word.inflection
            && !found.analyses.is_empty()
        {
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
                        self.word_row_content(ui, r, word, location);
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
                panel(ui, r);
                self.word_row_content(ui, r, word, location);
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
        if word.meanings.len() > 1 {
            text(
                ui,
                pos2(x, r.bottom() - 21.),
                &format!("+ {} more", word.meanings.len() - 1),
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
            panel(ui, r);
            if self.list_row(ui, r, i, quiz) {
                if quiz {
                    self.start(i);
                } else {
                    self.go(Page::List(i));
                }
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
            let word = w.clone();
            ui.push_id(n, |ui| self.word_row(ui, &word, Some((i, n))));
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
    fn start(&mut self, i: usize) {
        let list = &self.library.lists[i];
        self.quiz = Some(Quiz::new(list.name.clone(), list.words.clone()));
        self.go(Page::Quiz);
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
            rect(top.min + vec2(155., 0.), top.width() - 330., 38.),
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
        ui.painter().rect_filled(progress, 3, LINE);
        ui.painter().rect_filled(
            rect(
                progress.min,
                progress.width() * quiz.index as f32 / n as f32,
                6.,
            ),
            3,
            RED,
        );
        ui.add_space(22.);
        if quiz.index == n {
            let score = quiz.score();
            let r = row(ui, 210.);
            panel(ui, r);
            center(
                ui,
                r.center_top() + vec2(0., 46.),
                "Quiz complete",
                title(27.),
                INK,
            );
            center(
                ui,
                r.center_top() + vec2(0., 96.),
                &format!("{score} of {n} correct"),
                bold(23.),
                GREEN,
            );
            let again = button(
                ui,
                rect(r.center_top() + vec2(-182., 139.), 175., 45.),
                "Practice again",
                None,
                Outline,
            );
            let next = button(
                ui,
                rect(r.center_top() + vec2(7., 139.), 175., 45.),
                if score < n {
                    "Retry missed"
                } else {
                    "Choose a list"
                },
                None,
                Primary,
            );
            let missed = quiz.missed();
            for w in &missed {
                ui.add_space(12.);
                let r = row(ui, 72.);
                panel(ui, r);
                if hit(ui, r).on_hover_text("Open word page").clicked() {
                    self.show_word(w.clone());
                    return;
                }
                furigana(
                    ui,
                    rect(r.min + vec2(20., 0.), r.width() * 0.4, 72.),
                    &w.term,
                    &w.reading,
                    24.,
                    INK,
                    FuriganaLayout::Left,
                );
                fit(
                    ui,
                    rect(r.min + vec2(r.width() * 0.45, 0.), r.width() * 0.5, 72.),
                    &w.meanings[0],
                    font(17.),
                    GREEN,
                );
            }
            if again {
                *quiz = Quiz::new(
                    quiz.name.clone(),
                    quiz.questions.iter().map(|q| q.word.clone()).collect(),
                );
            }
            if next {
                if missed.is_empty() {
                    self.quiz = None;
                } else {
                    *quiz = Quiz::new(quiz.name.clone(), missed);
                }
            }
            return;
        }
        let q = &mut quiz.questions[quiz.index];
        let r = row(ui, 179.);
        panel(ui, r);
        if q.pick.is_some() && hit(ui, r).on_hover_text("Open word page").clicked() {
            let word = q.word.clone();
            self.show_word(word);
            return;
        }
        center(
            ui,
            r.center_top() + vec2(0., 31.),
            "Choose the English meaning",
            bold(16.),
            MUTED,
        );
        furigana(
            ui,
            rect(r.min + vec2(20., 52.), r.width() - 40., 110.),
            &q.word.term,
            &q.word.reading,
            44.,
            INK,
            FuriganaLayout::Centered,
        );
        ui.add_space(20.);
        let keyboard = self.dialog.is_none() && !ui.ctx().egui_wants_keyboard_input();
        let picked = q.pick.is_some();
        let mut clicked = None;
        for (idx, label) in q.choices.iter().enumerate() {
            let galley =
                ui.painter()
                    .layout(label.clone(), font(17.), INK, ui.available_width() - 112.);
            let r = row(ui, (galley.size().y + 24.).max(57.));
            let response = if !picked { Some(hit(ui, r)) } else { None };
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
                && (response.is_some_and(|r| r.clicked())
                    || keyboard && ui.input(|i| i.key_pressed(key)))
            {
                clicked = Some(idx);
            }
            ui.add_space(10.);
        }
        if let Some(pick) = clicked {
            q.pick = Some(pick);
        }
        let bottom = row(ui, 46.);
        if let Some(choice) = q.pick {
            let good = choice == q.answer;
            text(
                ui,
                bottom.left_center(),
                if good {
                    "Correct!"
                } else {
                    "The correct answer is highlighted in green."
                },
                bold(16.),
                if good { GREEN } else { RED },
            );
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
                quiz.index += 1;
                if quiz.index == n {
                    self.library.quizzes += 1;
                    self.library.correct += quiz.score() as u32;
                    self.library.answered += n as u32;
                    self.save();
                }
            }
        } else {
            text(
                ui,
                bottom.left_center(),
                "Use keys 1–4 to answer and Enter to continue.",
                font(14.),
                MUTED,
            );
        }
    }
}
