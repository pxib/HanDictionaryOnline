use super::*;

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
    pub(super) fn modal(&mut self, ctx: &Context, d: Dialog) {
        if let Dialog::Charts(charts) = d {
            self.charts_dialog(ctx, charts);
            return;
        }
        if let Dialog::Handwriting(pad) = d {
            self.handwriting_dialog(ctx, pad);
            return;
        }
        if matches!(d, Dialog::Conjugations) {
            self.conjugation_dialog(ctx);
            return;
        }
        if matches!(d, Dialog::Sentences) {
            self.sentences_dialog(ctx);
            return;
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
            Dialog::Conjugations
            | Dialog::Sentences
            | Dialog::Handwriting(_)
            | Dialog::Charts(_) => unreachable!(),
        };
        let frame = Frame::new().fill(WHITE).inner_margin(26).corner_radius(16);
        let id = Id::unique(heading);
        let modal = Modal::new(id)
            .area(Modal::default_area(id).fade_in(self.library.animations))
            .frame(frame)
            .show(ctx, |ui| self.dialog_body(ui, &d, heading));
        if !modal.inner && !modal.should_close() && self.dialog.is_none() {
            self.dialog = Some(d);
        }
    }
    fn dialog_body(&mut self, ui: &mut Ui, d: &Dialog, heading: &str) -> bool {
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
            | Dialog::Sentences
            | Dialog::Handwriting(_)
            | Dialog::Charts(_) => unreachable!(),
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
                            "Search with Ctrl+K. Submitted searches go to Jisho.org. View more sentences searches Tatoeba.org. Recent searches, lists and FSRS learning progress stay on this device.",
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
                            "Handwriting templates adapted from KanjiVG © Ulrich Apel, CC BY-SA 3.0. kanjivg.tagaini.net",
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
                            fit(ui, r.shrink2(vec2(13., 2.)), query, font(17.), INK);
                            icon(ui, Icon::Next, r.right_center() - vec2(12., 0.), 16., MUTED);
                            if response.clicked() {
                                self.trail.clear();
                                self.page = Page::Dictionary;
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
