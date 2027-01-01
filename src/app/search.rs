use super::*;
use crate::{kanji, reference, sentences::Example, tatoeba};
use details::{card, para};
use std::{collections::HashSet, sync::mpsc};
use wana_kana::IsJapaneseChar;

#[derive(Clone, Copy, Debug, Default, Eq, Hash, PartialEq)]
pub(super) enum Mode {
    #[default]
    Words,
    Kanji,
    Sentences,
}

impl Mode {
    pub(super) fn hint(self, width: f32) -> &'static str {
        match (self, width < 282.) {
            (Self::Words, false) => "Search kanji, kana, romaji, or English",
            (Self::Words, true) => "Search Japanese…",
            (Self::Kanji, false) => "Kanji, reading, or English meaning",
            (Self::Kanji, true) => "Find kanji…",
            (Self::Sentences, false) => "Japanese text or English keywords",
            (Self::Sentences, true) => "Find sentences…",
        }
    }

    pub(super) fn suggestions(self) -> [&'static str; 4] {
        match self {
            Self::Words => ["桜", "食べる", "ありがとう", "neko"],
            Self::Kanji => ["日本語", "water", "みず", "neko"],
            Self::Sentences => ["猫が魚を食べました。", "学校", "雨", "sky"],
        }
    }
}

#[derive(Default)]
pub(super) struct State {
    pub mode: Mode,
    pub(super) morphology: bool,
    pub(super) reading_menu: Option<usize>,
    characters: Vec<char>,
    sentences: Option<SentenceSearch>,
    limit: usize,
}

struct SentenceSearch {
    local: Option<mpsc::Receiver<Vec<Example>>>,
    examples: Vec<Example>,
    focus: Option<Word>,
    more: Option<String>,
    fetched: bool,
    online: Option<tatoeba::Pending>,
    error: bool,
}

fn japanese(q: &str) -> bool {
    q.chars().any(|c| c.is_kana() || c.is_kanji())
}

fn part_of_speech(tag: &str) -> &str {
    match tag {
        "ADJ" => "Adjective",
        "ADP" => "Adposition",
        "ADV" => "Adverb",
        "AUX" => "Auxiliary",
        "CCONJ" => "Coordinating conjunction",
        "DET" => "Determiner",
        "INTJ" => "Interjection",
        "NOUN" => "Noun",
        "NUM" => "Numeral",
        "PART" => "Particle",
        "PRON" => "Pronoun",
        "PROPN" => "Proper noun",
        "PUNCT" => "Punctuation",
        "SCONJ" => "Subordinating conjunction",
        "SYM" => "Symbol",
        "VERB" => "Verb",
        "X" => "Other",
        _ => tag,
    }
}

fn morphology_table(ui: &mut Ui, sentence: &str, tokens: &[crate::morphology::Token]) {
    let chars: Vec<_> = sentence.chars().collect();
    let columns = |r: Rect| {
        let w = r.width() * 0.29;
        [
            rect(r.min, w - 8., r.height()),
            rect(r.min + vec2(w, 0.), w - 8., r.height()),
            rect(r.min + vec2(w * 2., 0.), r.width() - w * 2., r.height()),
        ]
    };
    let header = row(ui, 30.);
    for (area, label) in columns(header)
        .into_iter()
        .zip(["Surface", "Lemma", "Part of speech"])
    {
        fit(ui, area, label, bold(14.), MUTED);
    }
    for token in tokens {
        let r = row(ui, 34.);
        if !ui.is_rect_visible(r) {
            continue;
        }
        let surface: String = chars[token.range.clone()].iter().collect();
        let [form, lemma, pos] = columns(r);
        line(ui, r.min, r.right_top());
        fit(ui, form, &surface, jp(17.), INK);
        fit(ui, lemma, &token.lemma, jp(17.), INK);
        fit(ui, pos, part_of_speech(token.pos), font(15.), MUTED);
        ui.interact(
            r,
            ui.scope_id().with(("morphology", token.range.start)),
            egui::Sense::hover(),
        )
        .on_hover_text(format!("{surface} → {}  ·  {}", token.lemma, token.pos));
    }
}

fn local_examples(query: &str, mut examples: Vec<Example>) -> Vec<Example> {
    let term = query
        .trim_end_matches(['。', '！', '？', '!', '?', '.'])
        .trim();
    if term.is_empty() {
        return vec![];
    }
    let english = term.to_ascii_lowercase();
    let matches = |ja: &str, en: &str| {
        ja.contains(term) || (term.is_ascii() && en.to_ascii_lowercase().contains(&english))
    };
    let mut seen = HashSet::new();
    examples.retain_mut(|e| {
        let Some(i) = e.translations.iter().position(|[en, _]| matches(&e.ja, en)) else {
            return false;
        };
        e.translations.swap(0, i);
        seen.insert(e.ja.clone())
    });
    for (_, ja, en) in FEATURES.iter() {
        if matches(ja, en) && seen.insert(ja.to_string()) {
            examples.push(Example::local(ja, en, ""));
        }
    }
    for [ja, en, credit] in reference::example_pairs() {
        if matches(ja, en) && seen.insert(ja.clone()) {
            examples.push(Example::local(ja, en, credit));
        }
    }
    // Prefer 猫 as a word over the same character in 猫背, and "cat" over "catch".
    let focus = Word::new(term, "", "", "");
    examples.sort_by_cached_key(|e| {
        let standalone = if term.is_ascii() {
            e.translations[0][0]
                .split(|c: char| !c.is_alphanumeric())
                .any(|w| w.eq_ignore_ascii_case(term))
        } else {
            e.focus(&focus)
        };
        (e.ja != query, !standalone, e.ja.len())
    });
    examples
}

impl State {
    pub(super) fn poll(&mut self) -> bool {
        if let Some(state) = &mut self.sentences {
            state.poll();
            return state.local.is_none() && state.online.is_none();
        }
        true
    }

    pub(super) fn reset_results(&mut self) {
        *self = Self {
            mode: self.mode,
            ..Default::default()
        };
    }

    pub(super) fn apply_tag(&mut self, query: &mut String) {
        for (tag, mode) in [
            ("#kanji", Mode::Kanji),
            ("#sentences", Mode::Sentences),
            ("#words", Mode::Words),
        ] {
            let q = query.trim();
            if let Some(term) = q.strip_suffix(tag).or_else(|| q.strip_prefix(tag)) {
                *query = term.trim().to_owned();
                self.mode = mode;
                break;
            }
        }
    }

    pub(super) fn start(&mut self, ctx: &Context, q: &str, library: &Library) {
        self.reset_results();
        self.limit = 20;
        if self.mode == Mode::Kanji {
            self.characters = kanji::search(q);
            return;
        }
        let pinned = library
            .sentences
            .iter()
            .map(|s| s.example.clone())
            .collect();
        let (tx, rx) = mpsc::channel();
        let query = q.to_owned();
        let ctx = ctx.clone();
        std::thread::spawn(move || {
            if tx.send(local_examples(&query, pinned)).is_ok() {
                ctx.request_repaint();
            }
        });
        let focus = if japanese(q) {
            reference::local_matches(q)
                .into_iter()
                .find(|w| w.term == q)
        } else {
            None
        };
        self.sentences = Some(SentenceSearch {
            local: Some(rx),
            examples: vec![],
            focus,
            more: japanese(q).then(|| tatoeba::search_url(q)),
            fetched: false,
            online: None,
            error: false,
        });
    }
}

impl SentenceSearch {
    fn poll(&mut self) {
        use mpsc::TryRecvError::Empty;
        if let Some(rx) = &self.local {
            match rx.try_recv() {
                Err(Empty) => return,
                result => {
                    self.examples = result.unwrap_or_default();
                    self.local = None;
                }
            }
        }
        if let Some(rx) = &self.online {
            match rx.try_recv() {
                Err(Empty) => return,
                Ok(Ok(page)) => {
                    self.more = page.paging.next;
                    self.fetched = true;
                    // New pages must be visible even for terms with hundreds of local hits.
                    for example in page.data.iter().rev().filter_map(Example::online) {
                        if !self.examples.iter().any(|e| e.ja == example.ja) {
                            self.examples.insert(0, example);
                        }
                    }
                }
                _ => self.error = true,
            }
            self.online = None;
        }
    }
}

impl App {
    pub(super) fn search_tabs(&mut self, ui: &mut Ui, p: Pos2) {
        let strip = rect(p, 262., 32.);
        ui.painter()
            .rect(strip, 8, WHITE, Stroke::new(1., LINE), StrokeKind::Inside);
        for (mode, label, offset, width, key, hint) in [
            (Mode::Words, "Words", 2., 77., egui::Key::Num1, "Ctrl+1"),
            (Mode::Kanji, "Kanji", 79., 72., egui::Key::Num2, "Ctrl+2"),
            (Mode::Sentences, "Sentences", 151., 109., egui::Key::Num3, "Ctrl+3"),
        ] {
            let tab = rect(p + vec2(offset, 2.), width, 28.);
            let response = hit(ui, tab);
            let selected = self.lookup.mode == mode;
            ui.painter().rect_filled(
                tab,
                6,
                if selected {
                    RED
                } else {
                    hover_color(&response, WHITE, PALE)
                },
            );
            // Account for the extra space above the glyphs in the bold font.
            center(
                ui,
                tab.center() - vec2(0., 2.),
                label,
                bold(14.),
                if selected { WHITE } else { INK },
            );
            let shortcut = self.dialog.is_none()
                && ui.input_mut(|i| i.consume_key(egui::Modifiers::COMMAND, key));
            if (response.on_hover_text(hint).clicked() || shortcut) && !selected {
                self.lookup.mode = mode;
                if !self.searched.is_empty() && self.query.trim() == self.searched {
                    self.search(ui.ctx());
                } else {
                    let draft = std::mem::take(&mut self.query);
                    self.clear();
                    self.query = draft;
                    ui.memory_mut(|m| m.request_focus(Id::unique("query")));
                }
            }
        }
    }

    pub(super) fn show_word_breakdown(&self) -> bool {
        japanese(&self.searched)
            && (self.searched.contains(['。', '！', '？', '、', '\n'])
                || (self.pending.is_none()
                    && self.results.is_empty()
                    && self.searched.chars().count() >= 4))
    }

    pub(super) fn breakdown(&mut self, ui: &mut Ui) {
        let q = self.searched.clone();
        let mut next = None;
        let mut picked = None;
        card(ui, |ui| {
            let header = row(ui, 32.);
            let dictionary = reference::available();
            if dictionary {
                let label = if self.lookup.morphology {
                    "Vocabulary"
                } else {
                    "Morphology"
                };
                let toggle = rect(header.right_top() - vec2(116., 0.), 116., 32.);
                if button(ui, toggle, label, None, Outline) {
                    self.lookup.morphology = !self.lookup.morphology;
                }
            }
            let title = if self.lookup.morphology || !dictionary {
                "Morphology"
            } else {
                "Sentence breakdown"
            };
            text(ui, header.left_center(), title, bold(17.), INK);
            ui.add_space(6.);
            let ready = self.sentence_links.prepare_priority(ui.ctx(), &q);
            let layout = self.sentence_links.layout_with_romaji(
                ui,
                &q,
                jp(23.),
                ui.available_width() - 44.,
                None,
                true,
            );
            let r = row(ui, layout.size.y.max(34.));
            next = self.sentence_links.paint(ui, r.min, &layout, r);
            self.sentence_speaker(ui, rect(r.right_top() - vec2(32., 0.), 32., 32.), &q);
            ui.add_space(9.);
            if !ready {
                para(ui, "Analyzing sentence…", font(15.), MUTED);
            } else if !dictionary || self.lookup.morphology {
                if !dictionary {
                    para(
                        ui,
                        "Add reference.bin and restart Kotoba for furigana and word links.",
                        font(15.),
                        MUTED,
                    );
                }
                morphology_table(ui, &q, self.sentence_links.tokens(&q));
            } else if self.sentence_links.vocabulary(&q).next().is_none() {
                para(ui, "No dictionary words recognized.", font(15.), MUTED);
            } else {
                let chars: Vec<_> = q.chars().collect();
                for (index, (range, word, reading)) in
                    self.sentence_links.vocabulary(&q).enumerate()
                {
                    let options = self.sentence_links.reading_options(&q, index);
                    let r = row(ui, 37.);
                    line(ui, r.min, r.right_top());
                    let response = hit(ui, r);
                    let surface: String = chars[range].iter().collect();
                    let title = if surface == word.term
                        || (surface.contains(|c: char| c.is_ascii_digit())
                            && dictionary::normalize(&surface) == dictionary::normalize(&word.term))
                    {
                        surface
                    } else {
                        format!("{surface} → {}", word.term)
                    };
                    let col = r.width() * 0.32;
                    fit(
                        ui,
                        rect(r.min, col - 8., 37.),
                        &title,
                        jp(17.),
                        hover_color(&response, INK, RED),
                    );
                    let kana = rect(r.min + vec2(col, 0.), col * 0.6 - 8., 37.);
                    if let Some(opts) = options {
                        let open = self.lookup.reading_menu == Some(index);
                        let toggle = hit(ui, kana)
                            .on_hover_text(format!("{} · Choose a reading", opts.label()));
                        if toggle.clicked() {
                            self.lookup.reading_menu = (!open).then_some(index);
                        }
                        let color = if !opts.manual && opts.support.is_some_and(|s| s < 75) {
                            RED
                        } else {
                            GREEN
                        };
                        fit(
                            ui,
                            rect(kana.min, kana.width() - 17., 37.),
                            reading,
                            font(15.),
                            color,
                        );
                        let p = kana.right_center() - vec2(8., 0.);
                        let y = if open { -2. } else { 2. };
                        ui.painter().add(egui::Shape::line(
                            vec![p - vec2(4., y), p + vec2(0., y), p + vec2(4., -y)],
                            Stroke::new(1.5, color),
                        ));
                    } else {
                        fit(ui, kana, reading, font(15.), MUTED);
                    }
                    fit(
                        ui,
                        rect(
                            r.min + vec2(col * 1.6, 0.),
                            r.width() - col * 1.6 - 25.,
                            37.,
                        ),
                        &word.meanings[0],
                        font(15.),
                        INK,
                    );
                    icon(ui, Icon::Next, r.right_center() - vec2(9., 0.), 15., MUTED);
                    if response.clicked() {
                        next = Some(word.clone());
                    }
                    if self.lookup.reading_menu == Some(index)
                        && let Some(opts) = options
                    {
                        let label = row(ui, 26.);
                        text(
                            ui,
                            label.left_center(),
                            &format!("{}  ·  Other readings", opts.label()),
                            bold(13.),
                            MUTED,
                        );
                        for (choice, (sound, other)) in opts.alternatives.iter().enumerate() {
                            let area = row(ui, 32.);
                            let pick = hit(ui, area);
                            let color = hover_color(&pick, INK, RED);
                            fit(
                                ui,
                                rect(area.min + vec2(12., 0.), col - 20., 32.),
                                sound,
                                jp(16.),
                                color,
                            );
                            fit(
                                ui,
                                rect(area.min + vec2(col, 0.), area.width() - col, 32.),
                                &other.meanings[0],
                                font(14.),
                                color,
                            );
                            if pick.clicked() {
                                picked = Some((index, choice));
                            }
                        }
                        ui.add_space(5.);
                    }
                }
            }
        });
        if let Some((index, choice)) = picked {
            let overrides = self.sentence_links.choose_reading(&q, index, choice);
            if let Some(pinned) = self
                .library
                .sentences
                .iter_mut()
                .find(|item| item.example.ja == q)
            {
                pinned.readings = overrides;
                self.save();
            }
            self.lookup.reading_menu = None;
            ui.ctx().request_repaint();
        }
        if let Some(word) = next {
            self.show_word(word);
        }
    }

    pub(super) fn search_results(&mut self, ui: &mut Ui, head: Rect) {
        ui.add_space(16.);
        if self.lookup.mode == Mode::Kanji {
            let count = self.lookup.characters.len();
            ui.painter().text(
                head.right_center(),
                egui::Align2::RIGHT_CENTER,
                format!("{count} kanji  ·  KANJIDIC2"),
                font(14.),
                MUTED,
            );
            if count == 0 {
                card(ui, |ui| {
                    para(
                        ui,
                        "No kanji found. Try a character, a reading like みず, or an English meaning like water.",
                        font(16.),
                        MUTED,
                    )
                });
            }
            for i in 0..count.min(self.lookup.limit) {
                let ch = self.lookup.characters[i];
                let mut target = None;
                card(ui, |ui| {
                    details::kanji_panel(ui, ch, kanji::kanji(ch).unwrap());
                    ui.add_space(6.);
                    let r = row(ui, 32.);
                    self.stroke_button(ui, rect(r.min + vec2(328., 0.), 152., 32.), ch);
                    if button(
                        ui,
                        rect(r.min, 140., 32.),
                        &format!("Words with {ch}"),
                        None,
                        Outline,
                    ) {
                        target = Some(Mode::Words);
                    }
                    if button(
                        ui,
                        rect(r.min + vec2(150., 0.), 168., 32.),
                        &format!("Sentences with {ch}"),
                        None,
                        Outline,
                    ) {
                        target = Some(Mode::Sentences);
                    }
                });
                if let Some(mode) = target {
                    self.query = ch.to_string();
                    self.lookup.mode = mode;
                    self.search(ui.ctx());
                    return;
                }
            }
            self.more_local(ui, count);
        } else if let Some(mut state) = self.lookup.sentences.take() {
            if japanese(&self.searched) {
                self.breakdown(ui);
            }
            self.sentence_results(ui, &mut state);
            self.lookup.sentences = Some(state);
        }
    }

    fn more_local(&mut self, ui: &mut Ui, count: usize) {
        if count > self.lookup.limit {
            let area = row(ui, 40.);
            if button(ui, area, "Show more results", None, Outline) {
                self.lookup.limit += 20;
            }
        }
    }

    fn sentence_results(&mut self, ui: &mut Ui, state: &mut SentenceSearch) {
        let count = state.examples.len();
        let header = row(ui, 40.);
        text(
            ui,
            header.left_center(),
            "Example sentences",
            bold(19.),
            INK,
        );
        if state.local.is_some() {
            para(ui, "Searching local examples…", font(15.), MUTED);
            return;
        }
        if let Some(url) = &state.more {
            let label = if state.error {
                "Retry Tatoeba"
            } else if state.online.is_some() {
                "Loading…"
            } else if state.fetched {
                "More from Tatoeba"
            } else {
                "Search Tatoeba"
            };
            if button(
                ui,
                rect(header.right_top() - vec2(168., 0.), 168., 36.),
                label,
                None,
                Outline,
            ) && state.online.is_none()
            {
                state.error = false;
                state.online = Some(tatoeba::fetch(url.clone(), ui.ctx().clone()));
            }
        }
        ui.add_space(9.);
        if state.error {
            para(
                ui,
                "Could not load examples from Tatoeba. Check your connection and try again.",
                font(15.),
                RED,
            );
        } else if count == 0 && state.online.is_none() {
            para(
                ui,
                "No matching examples. Try a shorter phrase.",
                font(16.),
                MUTED,
            );
        }
        for example in state.examples.iter().take(self.lookup.limit) {
            let [en, credit] = &example.translations[0];
            card(ui, |ui| {
                let layout = self.sentence_links.layout_with_romaji(
                    ui,
                    &example.ja,
                    jp(20.),
                    ui.available_width() - 100.,
                    state.focus.as_ref(),
                    true,
                );
                let r = row(ui, layout.size.y.max(30.));
                if let Some(word) = self.sentence_links.paint(ui, r.min, &layout, r) {
                    self.show_word(word);
                }
                let p = r.right_top() + vec2(0., (layout.first_base_center() - 15.).max(0.));
                // An English or full-sentence search may have no focus word.
                // Keep a valid bilingual pair without inventing a cloze target.
                let sentence;
                let anchor = if let Some(word) = &state.focus {
                    word
                } else {
                    sentence = Word::new(&example.ja, "", en, "Sentence");
                    &sentence
                };
                self.pin_example(
                    ui,
                    rect(p - vec2(95., 0.), 30., 30.),
                    anchor,
                    &example.ja,
                    || Some(example.clone()),
                );
                self.sentence_speaker(ui, rect(p - vec2(63., 0.), 30., 30.), &example.ja);
                if button(
                    ui,
                    rect(p - vec2(30., 0.), 30., 30.),
                    "",
                    Some(self.copy_icon("sentence", &example.ja)),
                    Plain,
                ) {
                    self.copy_sentence_dialog(&example.ja, en);
                }
                ui.add_space(6.);
                para(ui, en, font(16.), INK);
                ui.add_space(6.);
                para(ui, credit, font(13.), MUTED);
            });
        }
        self.more_local(ui, count);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sentence_search_finds_dictionary_featured_and_pinned_examples() {
        let cats = local_examples("猫", vec![]);
        assert!(!cats.is_empty());
        assert!(cats.iter().all(|e| e.ja.contains('猫')));
        assert!(
            cats.iter()
                .any(|e| e.translations[0][1].contains("Tatoeba"))
        );
        let sky = local_examples("BLUE SKY", vec![]);
        assert!(sky.iter().any(|e| e.ja == "青空に白い雲が浮かんでいる。"));
        let pair = Example::local("猫が魚を食べました。", "A cat ate fish.", "");
        let results = local_examples(&pair.ja, vec![pair.clone(), pair.clone()]);
        assert_eq!(results[0].ja, pair.ja);
        assert_eq!(results.iter().filter(|e| e.ja == pair.ja).count(), 1);
    }

    #[test]
    fn tags_work_before_or_after_the_query() {
        let mut state = State::default();
        for (query, mode) in [
            ("猫#kanji", Mode::Kanji),
            ("#sentences 猫", Mode::Sentences),
            ("猫 #words", Mode::Words),
        ] {
            let mut q = query.to_owned();
            state.apply_tag(&mut q);
            assert_eq!(state.mode, mode);
            assert_eq!(q, "猫");
        }
    }
}
