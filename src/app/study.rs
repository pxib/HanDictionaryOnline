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
        let title = rect(head.min + vec2(110., 0.), head.width() - 380., 38.);
        let query = self.searched.replace(['\r', '\n'], " ");
        let mut job = egui::text::LayoutJob::simple_singleline(
            format!("Results for “{query}”"),
            bold(21.),
            INK,
        );
        job.wrap = egui::text::TextWrapping::truncate_at_width(title.width());
        let galley = ui.painter().layout_job(job);
        let pos = title.left_center() - vec2(0., galley.size().y / 2.);
        ui.painter().galley(pos, galley, INK);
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
            FuriganaLayout::Headword,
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

    pub(super) fn lists(&mut self, ui: &mut Ui) {
        let head = row(ui, 46.);
        text(ui, head.left_center(), "My lists", title(29.), INK);
        if button(
            ui,
            rect(head.right_top() - vec2(134., 0.), 134., 44.),
            "New list",
            Some(Icon::Plus),
            Primary,
        ) {
            self.open(Dialog::Name(None, None));
        }
        let sub = row(ui, 38.);
        let total = self.library.lists.iter().map(|l| l.words.len()).sum();
        text(
            ui,
            sub.left_center(),
            &format!("{} saved on this device", count(total)),
            font(16.),
            MUTED,
        );
        ui.add_space(16.);
        self.list_cards(ui, false);
        ui.add_space(20.);
        self.jlpt_decks(ui);
    }

    pub(super) fn list_cards(&mut self, ui: &mut Ui, quiz: bool) {
        if self.library.lists.iter().all(|l| l.words.is_empty()) && quiz {
            let r = row(ui, 122.);
            panel(ui, r);
            text(
                ui,
                r.min + vec2(20., 32.),
                "Add words to a list to start a quiz.",
                font(17.),
                INK,
            );
            if button(
                ui,
                rect(r.min + vec2(20., 60.), 150., 42.),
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
        if edit(
            ui,
            rect(bar.min, 320., 42.),
            "filter",
            &mut self.filter,
            "Filter words in this list",
        ).changed() {
            self.list_page = 0;
        }
        text(
            ui,
            bar.left_center() + vec2(340., 0.),
            &count(self.library.lists[i].words.len()),
            font(15.),
            MUTED,
        );
        ui.add_space(20.);
        const PAGE_SIZE: usize = 25;
        let query = self.filter.trim().to_lowercase();
        let matches: Vec<_> = self.library.lists[i].words.iter().enumerate()
            .filter(|(_, word)| query.is_empty() || word.matches(&query))
            .map(|(index, _)| index)
            .collect();
        let pages = matches.len().div_ceil(PAGE_SIZE);
        self.list_page = self.list_page.min(pages.saturating_sub(1));
        if pages > 1 {
            self.list_navigation(ui, pages, bar);
        }
        for &index in matches.iter().skip(self.list_page * PAGE_SIZE).take(PAGE_SIZE) {
            ui.push_id(index, |ui| self.word_row(ui, index, Some(i)));
        }
        if pages > 1 {
            self.list_navigation(ui, pages, bar);
        }
        if matches.is_empty() {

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

    fn list_navigation(&mut self, ui: &mut Ui, pages: usize, bar: Rect) {
        let line = row(ui, 48.);
        center(ui, line.center(), &format!("Page {} of {pages}", self.list_page + 1), font(16.), MUTED);
        let previous = rect(line.left_top(), 110., 38.);
        let next = rect(line.right_top() - vec2(110., 0.), 110., 38.);
        if self.list_page > 0 && button(ui, previous, "Previous", None, Outline) {
            self.list_page -= 1;
        } else if self.list_page + 1 < pages && button(ui, next, "Next", None, Outline) {
            self.list_page += 1;
        } else {
            return;
        }
        ui.scroll_to_rect(bar, Some(egui::Align::TOP));
    }

    fn skill_picker(&mut self, ui: &mut Ui, r: Rect) {
        ui.scope_builder(
            UiBuilder::new().max_rect(rect(r.right_center() - vec2(212., 18.), 212., 36.)),
            |ui| {
                ui.style_mut().override_font_id = Some(font(16.));
                ui.spacing_mut().interact_size.y = 34.;
                let caption = self.skill.label();
                dropdown(
                    ui,
                    "list exercise",
                    |combo| combo.selected_text(caption).width(211.),
                    |ui| {
                        for skill in Skill::BASIC.into_iter().chain(Skill::SENTENCES) {
                            dropdown_value(ui, &mut self.skill, skill, skill.label());
                        }
                    },
                );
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
        if self.skill == Skill::Handwriting && selected.is_empty() {
            self.notify("Add a word with a supported kanji to practice handwriting.");
            return;
        }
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
}
