use egui::{
    Color32, Context, Frame, Id, Key, Modal, Pos2, Rect, ScrollArea, Stroke, StrokeKind, TextEdit,
    TextureHandle, Ui, UiBuilder, pos2, vec2,
};
use std::{
    path::PathBuf,
    time::{Duration, Instant, SystemTime, UNIX_EPOCH},
};
fn search_label(ui: &Ui, query: &str, font: egui::FontId, width: f32) -> String {
    let label = query.split_whitespace().collect::<Vec<_>>().join(" ");
    let mut job = egui::text::LayoutJob::simple_singleline(label.clone(), font, INK);
    job.wrap.max_width = width;
    job.wrap.max_rows = 1;
    job.wrap.break_anywhere = true;
    let layout = ui.painter().layout_job(job);
    if layout.elided {
        layout.rows[0].glyphs.iter().map(|glyph| glyph.chr).collect()
    } else {
        label
    }
}

mod charts;
mod dashboard;
mod details;
mod dialogs;
mod handwriting;
mod input;
mod jlpt;
mod quiz_view;
mod scan;
mod search;
mod sentence_links;
mod sentence_quiz;
mod strokes;
mod study;
#[cfg(test)]
mod tests;
use crate::{
    audio,
    data::{self, Library, List, Word},
    dictionary,
    learning::Skill,
    quiz::{Playback, Quiz, Target},
    style::{ButtonStyle::*, *},
};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
enum Page {
    Dictionary,
    Dashboard,
    Lists,
    List(usize),
    Quiz,
    Settings,
}
enum Dialog {
    Scan(Box<scan::Scan>),
    Charts(charts::Charts),
    Handwriting(Box<handwriting::Pad>),
    ResetHandwriting,
    Remove(usize, usize),
    Save(Word),
    Name(Option<usize>, Option<Word>),
    Delete(usize),
    Manual(usize, Option<usize>),
    About,
    History,
    Conjugations,
    Sentences,
    CopyText {
        return_to_sentences: bool,
        is_word: bool,
        pitch: String,
        sentence: String,
        translation: String,
        romaji: String,
    },
    Strokes(strokes::Preview),
}

static FEATURES: std::sync::LazyLock<Vec<data::Feature>> = std::sync::LazyLock::new(data::featured);

pub struct App {
    pub(crate) capture_key: bool,
    library: Library,
    path: PathBuf,
    read_error: bool,
    error: Option<String>,
    toasts: Vec<(String, Instant, Option<Instant>)>,
    page: Page,
    last_view: Option<Id>,
    new_results: bool,
    art: Option<TextureHandle>,
    feature_day: Option<u64>,
    featured_words: Vec<dictionary::FeaturedWord>,
    feature: usize,
    jlpt: Option<jlpt::Download>,
    pending_featured: Option<dictionary::PendingFeatured>,
    query: String,
    searched: String,
    lookup: search::State,
    pending: Option<dictionary::Pending>,
    pronunciation: Option<audio::Pending>,
    audio_cache_stats: Option<(usize, u64)>,
    results: Vec<Word>,
    other_results_open: bool,
    source: String,
    dialog: Option<Dialog>,
    dialog_opened_at: Option<f64>,
    dialog_layer: Option<egui::LayerId>,
    dialog_fade: Option<dialogs::DialogFade>,
    fields: [String; 3],
    quiz: Option<Quiz>,
    quiz_pad: Option<Box<handwriting::Writing>>,
    skill: Skill,
    list_page: usize,
    filter: String,
    trail: Vec<details::WordPage>,
    next_detail_id: u64,
    sentence_links: sentence_links::SentenceLinks,
    examples: crate::sentences::Catalog,
    dashboard_summary: Option<Box<dashboard::Summary>>,
    sentence_tab: bool,
    last_copy: Option<(Id, Instant)>,
    copy_selected: [bool; 4],
    closing_sentence_copy: Option<Dialog>,
    closing_strokes: Option<strokes::Preview>,
}

impl App {
    pub fn new(ctx: &Context, path: PathBuf) -> Self {
        setup(ctx);
        let loaded = Library::load(&path);
        let error = loaded.as_ref().err().map(|_| {
            "Could not read library.json. Changes are temporary to protect your file.".to_owned()
        });
        let library = loaded.unwrap_or_default();
        set_animations(ctx, library.animations);
        let mut examples = crate::sentences::Catalog::default();
        if crate::reference::available() {
            examples.start_warm(&library);
        }
        let mut sentence_links = sentence_links::SentenceLinks::default();
        sentence_links.sync_overrides(&library.sentences);
        Self {
            library,
            last_view: None,
            new_results: false,
            path,
            read_error: error.is_some(),
            error,
            art: None,
            page: Page::Dictionary,
            feature_day: None,
            featured_words: Vec::new(),
            feature: 0,
            jlpt: None,
            pending_featured: None,
            toasts: Vec::new(),
            query: String::new(),
            searched: String::new(),
            lookup: Default::default(),
            pending: None,
            pronunciation: None,
            audio_cache_stats: None,
            results: Vec::new(),
            other_results_open: false,
            source: String::new(),
            capture_key: false,
            dialog: None,
            dialog_opened_at: None,
            dialog_layer: None,
            dialog_fade: None,
            fields: Default::default(),
            quiz: None,
            quiz_pad: None,
            skill: Skill::default(),
            list_page: 0,
            filter: String::new(),
            trail: vec![],
            next_detail_id: 0,
            sentence_links,
            examples,
            dashboard_summary: None,
            sentence_tab: false,
            last_copy: None,
            copy_selected: [true, false, false, false],
            closing_sentence_copy: None,
            closing_strokes: None,
        }
    }
    fn save(&mut self) {
        self.dashboard_summary = None;
        if !self.read_error {
            self.error = self
                .library
                .save(&self.path)
                .err()
                .map(|e| format!("Could not save changes — {e}"));
        }
    }
    fn copy_icon(&self, kind: &'static str, text: &str) -> Icon {
        if let Some((id, until)) = self.last_copy
            && id == Id::unique((kind, text))
            && Instant::now() < until
        {
            return Icon::Check;
        }
        Icon::Copy
    }

    fn mark_copied(&mut self, ctx: &Context, kind: &'static str, text: &str) {
        let duration = Duration::from_millis(1500);
        self.last_copy = Some((Id::unique((kind, text)), Instant::now() + duration));
        ctx.request_repaint_after(duration);
    }

    fn copy_word_dialog(&mut self, term: &str, reading: &str) {
        use wana_kana::ConvertJapanese;
        let kana = if reading.is_empty() { term } else { reading };
        self.copy_selected = [true, false, false, false];
        self.open(Dialog::CopyText {
            return_to_sentences: false,
            is_word: true,
            sentence: term.to_owned(),
            translation: kana.to_owned(),
            pitch: crate::pitch::accent(term, kana)
                .map(|accent| format!("{kana} [{accent}]"))
                .unwrap_or_default(),
            romaji: kana.to_romaji(),
        });
    }

    fn copy_sentence_dialog(&mut self, sentence: &str, translation: &str) {
        self.copy_selected = [true, false, false, false];
        let romaji = self.sentence_links.romaji(sentence);
        self.open(Dialog::CopyText {
            return_to_sentences: false,
            is_word: false,
            pitch: String::new(),
            sentence: sentence.to_owned(),
            translation: translation.to_owned(),
            romaji,
        });
    }

    fn notify(&mut self, s: impl Into<String>) {
        let now = Instant::now();
        if let Some((_, _, replaced)) = self.toasts.last_mut() {
            *replaced = Some(now);
        }
        self.toasts.push((s.into(), now + Duration::from_secs(2), None));
    }
    fn audio_cache_dir(&self) -> PathBuf {
        self.path.with_file_name("audio-cache")
    }

    fn stop_audio(&mut self) {
        if let Some(pending) = self.pronunciation.take() {
            pending.stop();
        }
        if let Some(q) = self
            .quiz
            .as_mut()
            .and_then(|quiz| quiz.questions.get_mut(quiz.index))
            && q.playback == Playback::Waiting
        {
            q.playback = Playback::Idle;
        }
    }

    fn play_audio(&mut self, ctx: &Context, utterance: audio::Utterance) {
        self.stop_audio();
        self.audio_cache_stats = None;
        self.pronunciation = Some(audio::play(
            self.audio_cache_dir(),
            utterance,
            self.library.tts_layers,
            ctx.clone(),
        ));
        ctx.request_repaint();
    }

    fn sentence_speaker(&mut self, ui: &mut Ui, area: Rect, sentence: &str) {
        if !ui.is_rect_visible(area) {
            ui.skip_ahead_auto_ids(1);
            return;
        }
        let active = self.pronunciation.as_ref().filter(|pending| {
            matches!(&pending.utterance, audio::Utterance::Sentence(text) if text == sentence)
        });
        let response = hit(ui, area);
        let label = match active {
            Some(pending) if pending.is_playing() => "Playing sentence… (click to stop)",
            Some(_) => "Loading sentence… (click to cancel)",
            None if self.library.tts_layers == audio::TtsLayers::JishoOnly => {
                "Sentence playback requires Edge TTS or Windows TTS"
            }
            None => "Play Japanese sentence",
        };
        let color = if active.is_some() {
            RED
        } else {
            hover_color(&response, MUTED, RED)
        };
        if active.is_some_and(|pending| !pending.is_playing()) && self.library.animations {
            egui::Spinner::new()
                .color(color)
                .paint_at(ui, area.shrink2(vec2(6., 5.)));
        } else {
            icon(ui, Icon::Speaker, area.center(), 18., color);
        }
        if response.clicked() {
            if active.is_some() {
                self.stop_audio();
            } else if self.library.tts_layers == audio::TtsLayers::JishoOnly {
                self.notify(label);
            } else {
                self.play_audio(ui.ctx(), audio::Utterance::Sentence(sentence.to_owned()));
            }
        }
        response.on_hover_text(label);
    }
    fn go(&mut self, page: Page) {
        self.dashboard_summary = None;
        if page == Page::Settings {
            self.audio_cache_stats = None;
        }
        self.trail.clear();
        self.page = page;
        self.list_page = 0;
        self.filter.clear();
    }
    fn open(&mut self, d: Dialog) {
        self.closing_sentence_copy = None;
        self.closing_strokes = None;
        self.dialog_opened_at = None;
        self.fields = Default::default();
        if let Dialog::Name(Some(i), _) = d {
            self.fields[0] = self.library.lists[i].name.clone();
        }
        if let Dialog::Manual(i, Some(n)) = d {
            let w = &self.library.lists[i].words[n];
            self.fields = [w.term.clone(), w.reading.clone(), w.meanings[0].clone()];
        }
        self.dialog = Some(d);
    }
    fn clear(&mut self) {
        self.lookup.reset_results();
        self.searched.clear();
        self.query.clear();
        self.results.clear();
        self.other_results_open = false;
        self.pending = None;
    }
    fn search(&mut self, ctx: &Context) {
        self.lookup.apply_tag(&mut self.query);
        let q = self.query.trim().to_owned();
        if q.is_empty() {
            self.clear();
            return;
        }
        if self.lookup.mode != search::Mode::Words {
            self.pending = None;
            self.results.clear();
            self.searched = q;
            self.lookup.start(ctx, &self.searched, &self.library);
            return;
        }
        self.lookup.reset_results();
        if self.pending.is_some() && self.searched == q {
            return;
        }
        self.results = self.library.local(&q);
        self.other_results_open = false;
        self.new_results = true;
        self.searched = q.clone();
        if self
            .results
            .iter()
            .any(|word| dictionary::verified_match(word, &dictionary::inflection_surface(&q)))
        {
            dictionary::prioritize_results(&mut self.results, &q);
        }
        self.pending = Some(dictionary::search(q, ctx.clone()));
        self.source = "Searching Jisho…".into();
    }
    fn poll(&mut self) {
        use std::sync::mpsc::TryRecvError;
        let Some(rx) = &self.pending else { return };
        let result = match rx.try_recv() {
            Err(TryRecvError::Empty) => return,
            Err(TryRecvError::Disconnected) => Err("Disconnected".to_string()),
            Ok(r) => r,
        };
        if let Ok((words, false)) = result {
            self.new_results |= !words.is_empty();
            for word in words {
                if let Some(existing) = self.results.iter_mut().find(|w| w.same(&word)) {
                    existing.merge_inflection(&word);
                } else {
                    self.results.push(word);
                }
            }
            dictionary::prioritize_results(&mut self.results, &self.searched);
            self.source = "Searching Jisho…  ·  Local matches".into();
            self.poll();
            return;
        }
        self.pending = None;
        match result {
            Ok((mut words, true)) if !words.is_empty() => {
                let surface = dictionary::inflection_surface(&self.searched);
                if words
                    .iter()
                    .any(|word| dictionary::verified_match(word, &surface))
                {
                    let query = dictionary::normalize(&self.searched);
                    for word in &self.results {
                        if (dictionary::exact_match(word, &query)
                            || dictionary::exact_match(word, &surface))
                            && !words.iter().any(|existing| existing.same(word))
                        {
                            words.push(word.clone());
                        }
                    }
                }
                dictionary::prioritize_results(&mut words, &self.searched);
                self.results = words;
                self.new_results = true;
                self.source = "Jisho.org  ·  JMdict".into();
                self.library.remember(&self.searched, &self.results);
                self.save();
            }
            Ok(_) => {
                self.source = if self.results.is_empty() {
                    "No results on Jisho"
                } else {
                    "Local matches"
                }
                .into()
            }
            Err(_) => {
                self.source = if self.results.is_empty() {
                    "Jisho unavailable"
                } else {
                    "Jisho unavailable  ·  Local results"
                }
                .into();
            }
        }
    }
    pub fn ui(&mut self, ui: &mut Ui) {
        self.paste_scan(ui.ctx());
        if self.dialog.is_none()
            && ui.input_mut(|i| {
                i.consume_key(egui::Modifiers::COMMAND, Key::O)
            })
        {
            self.open(Dialog::Scan(Box::default()));
        }
        self.poll_jlpt();
        self.poll();
        self.lookup.poll();
        if self.examples.poll_warm() && self.page == Page::Dashboard {
            self.dashboard_summary = None;
        }
        if let Some(pending) = &self.pronunciation {
            let finished = match pending.result.try_recv() {
                Ok(result) => Some(result),
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    Some(Err("Pronunciation unavailable".into()))
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => None,
            };
            if let Some(result) = finished {
                self.pronunciation = None;
                if let Some(q) = self
                    .quiz
                    .as_mut()
                    .and_then(|quiz| quiz.questions.get_mut(quiz.index))
                    && q.playback == Playback::Waiting
                {
                    q.playback = if result.is_ok() {
                        Playback::Heard
                    } else {
                        Playback::Failed
                    };
                }
                if let Err(message) = result {
                    self.notify(message);
                }
            }
        }
        let ctx = ui.ctx().clone();
        set_show_romaji(&ctx, self.library.show_romaji);
        let screen = ui.max_rect();
        ui.painter().rect_filled(screen, 0, BG);
        let width = (screen.width() - 64.).min(1100.);
        let margin = (screen.width() - width) * 0.5;
        self.header(ui, margin);
        if let Some(e) = &self.error {
            let r = row(ui, 34.);
            ui.painter().rect_filled(r, 0, PALE);
            fit(ui, r.shrink2(vec2(margin, 0.)), e, bold(14.), RED);
        }
        if self.page == Page::Dictionary && self.trail.is_empty() {
            self.banner(ui, margin);
        }
        if !self.trail.is_empty() && self.word_navigation(ui, margin) {
            return;
        }
        let view = Id::unique((
            self.page,
            self.trail.last().map(|p| p.id),
            self.page == Page::Quiz && self.quiz.is_some(),
        ));
        let changed = self.last_view.replace(view).is_some_and(|old| old != view);
        let progress = entrance(&ctx, "page entrance", changed, 0.18);
        let body = ui
            .available_rect_before_wrap()
            .shrink2(vec2(margin, 0.))
            .translate(vec2(0., 6. * (1. - progress)));
        let mut content = ui.new_child(UiBuilder::new().id_salt("main body").max_rect(body));
        content.multiply_opacity(0.35 + 0.65 * progress);
        ScrollArea::vertical()
            .id_salt((
                self.page,
                &self.searched,
                self.lookup.mode,
                self.quiz
                    .as_ref()
                    .filter(|_| self.page == Page::Quiz)
                    .map(|q| q.index),
                self.trail.last().map(|p| p.id),
            ))
            .auto_shrink([false, false])
            .show(&mut content, |ui| {
                ui.set_width(width);
                if !self.trail.is_empty() {
                    self.word_page(ui);
                    ui.add_space(30.);
                    return;
                }
                let compact_quiz = self.page == Page::Quiz && quiz_view::compact(ui);
                ui.add_space(if compact_quiz { 8. } else { 28. });
                match self.page {
                    Page::Dictionary if self.searched.is_empty() => self.home(ui),
                    Page::Dictionary => self.results(ui),
                    Page::Dashboard => self.dashboard(ui),
                    Page::Lists => self.lists(ui),
                    Page::List(i) => self.list(ui, i),
                    Page::Quiz => self.quiz_page(ui),
                    Page::Settings => self.settings(ui),
                }
                ui.add_space(30.);
            });
        self.show_dialogs(&ctx);
        let now = Instant::now();
        let slide = Duration::from_millis(500);
        self.toasts.retain(|(msg, until, replaced)| {
            // Freeze the slide during replacement so the incoming toast can pass over it.
            let motion_time = replaced.unwrap_or(now);
            let opacity = (1. - now.duration_since(motion_time).as_secs_f32() / 0.2).max(0.);
            let elapsed = Duration::from_secs(2)
                .saturating_sub(until.saturating_duration_since(motion_time));
            let motion = elapsed.min(slide)
                .saturating_sub(motion_time.saturating_duration_since(*until));
            if opacity == 0. || (motion_time >= *until && motion.is_zero()) {
                return false;
            }

            let mut p = ctx.layer_painter(egui::LayerId::new(
                egui::Order::Tooltip,
                Id::unique("toast"),
            ));
            p.set_opacity(opacity);
            let galley = p.layout(msg.clone(), bold(15.), WHITE, 440.);
            let size = galley.size() + vec2(42., 22.);
            let progress = motion.as_secs_f32() / slide.as_secs_f32();
            let offset = (42. + size.y / 2.) * (1. - progress).powi(3);
            let pos = screen.center_bottom() + vec2(0., offset - 42.);
            let r = Rect::from_center_size(pos, size);
            p.rect_filled(r, 10, INK);
            p.galley(r.min + vec2(21., 11.), galley, WHITE);
            if motion < slide || now >= *until || replaced.is_some() {
                ctx.request_repaint();
            } else {
                ctx.request_repaint_after(until.duration_since(now));
            }
            true
        });
    }
    fn header(&mut self, ui: &mut Ui, margin: f32) {
        let r = row(ui, 72.);
        ui.painter().rect_filled(r, 0, WHITE);
        line(ui, r.left_bottom(), r.right_bottom());
        let left = r.left_center() + vec2(margin, 0.);
        let logo = Rect::from_center_size(left + vec2(19., 0.), vec2(38., 38.));
        ui.painter().rect_filled(logo, 10, RED);
        icon(ui, Icon::Book, logo.center(), 25., WHITE);
        text(ui, left + vec2(49., -1.), "Kotoba", title(25.), INK);
        if hit(ui, rect(left - vec2(0., 23.), 150., 46.)).clicked() {
            self.go(Page::Dictionary);
            self.lookup.mode = search::Mode::Words;
            self.clear();
        }
        let compact = r.width() < 910.;
        let mut x = if compact {
            left.x + 151.
        } else {
            r.center().x - 273.
        };
        for (page, name, i, w) in [
            (Page::Dictionary, "Dictionary", Icon::Book, 114.),
            (Page::Dashboard, "Dashboard", Icon::Dashboard, 124.),
            (Page::Lists, "My lists", Icon::Lists, 94.),
            (Page::Quiz, "Quiz", Icon::Quiz, 72.),
        ] {
            let active =
                self.page == page || (page == Page::Lists && matches!(self.page, Page::List(_)));
            let w = if compact { w - 20. } else { w };
            let tab = rect(pos2(x, r.top()), w, r.height());
            let response = hit(ui, tab);
            let color = hover_color(&response, if active { RED } else { MUTED }, RED);
            if !compact {
                icon(ui, i, tab.left_center() + vec2(13., 0.), 20., color);
            }
            text(
                ui,
                tab.left_center() + vec2(if compact { 6. } else { 31. }, 0.),
                name,
                bold(16.),
                color,
            );
            if active {
                ui.painter()
                    .rect_filled(rect(tab.left_bottom() - vec2(0., 3.), w, 3.), 2, RED);
            }
            if response.clicked() {
                self.go(page);
            }
            x += w + if compact { 6. } else { 18. };
        }
        let right = r.right_center() - vec2(margin, 0.);
        let wide = r.width() >= 1030.;
        let settings = rect(
            right
                - vec2(
                    if wide {
                        258.
                    } else if compact {
                        126.
                    } else {
                        190.
                    },
                    18.,
                ),
            if compact { 36. } else { 103. },
            36.,
        );
        if button(
            ui,
            settings,
            if compact { "" } else { "Settings" },
            Some(Icon::Settings),
            if self.page == Page::Settings {
                Outline
            } else {
                Plain
            },
        ) {
            self.go(Page::Settings);
        }
        if button(
            ui,
            rect(
                right - vec2(if wide { 151. } else { 82. }, 18.),
                if wide { 95. } else { 36. },
                36.,
            ),
            if wide { "History" } else { "" },
            Some(Icon::History),
            Plain,
        ) {
            self.open(Dialog::History);
        }
        line(ui, right - vec2(43., 11.), right - vec2(43., -11.));
        if button(
            ui,
            rect(right - vec2(33., 18.), 36., 36.),
            "",
            Some(Icon::Info),
            Plain,
        ) {
            self.open(Dialog::About);
        }
    }
    fn settings(&mut self, ui: &mut Ui) {
        let head = row(ui, 44.);
        text(ui, head.left_center(), "Settings", title(29.), INK);
        ui.add_space(20.);
        let r = row(ui, 190.);
        panel(ui, r);
        let p = r.min + vec2(24., 0.);
        text(ui, p + vec2(0., 27.), "Reading display", bold(19.), INK);
        let response = check_box(
            ui,
            rect(p + vec2(0., 48.), 124., 32.),
            &mut self.library.show_romaji,
            "Show romaji",
            17.,
        );
        if response.changed() {
            set_show_romaji(ui.ctx(), self.library.show_romaji);
            self.save();
        }
        text(
            ui,
            p + vec2(0., 91.),
            "Display Latin-script readings throughout Kotoba.",
            font(15.),
            MUTED,
        );
        line(ui, p + vec2(0., 112.), r.right_top() + vec2(-24., 112.));
        furigana(
            ui,
            rect(p + vec2(0., 119.), r.width() - 48., 65.),
            "気を付ける",
            "きをつける",
            25.,
            INK,
            FuriganaLayout::Left,
        );
        ui.add_space(16.);
        let r = row(ui, 92.);
        panel(ui, r);
        let p = r.min + vec2(24., 0.);
        text(ui, p + vec2(0., 27.), "Motion", bold(19.), INK);
        if check_box(
            ui,
            rect(p + vec2(0., 45.), 190., 32.),
            &mut self.library.animations,
            "Enable animations",
            17.,
        ).changed()
        {
            set_animations(ui.ctx(), self.library.animations);
            self.save();
        }
        ui.add_space(16.);
        let r = row(ui, 128.);
        panel(ui, r);
        let p = r.min + vec2(24., 0.);
        text(ui, p + vec2(0., 27.), "TTS layers", bold(19.), INK);
        let previous = self.library.tts_layers;
        {
            let ui = &mut ui.new_child(UiBuilder::new().max_rect(rect(
                p + vec2(0., 48.),
                r.width() - 48.,
                36.,
            )));
            ui.style_mut().override_font_id = Some(font(16.));
            ui.spacing_mut().interact_size.y = 30.;
            let caption = self.library.tts_layers.label();
            dropdown(
                ui,
                "tts layers",
                |combo| {
                    combo
                        .selected_text(caption)
                        .width((r.width() - 48.).min(370.))
                },
                |ui| {
                    for layers in audio::TtsLayers::ALL {
                        dropdown_value(ui, &mut self.library.tts_layers, layers, layers.label());
                    }
                },
            );
        }
        if previous != self.library.tts_layers {
            self.save();
        }
        let cache_dir = self.audio_cache_dir();
        let (cached_files, cached_bytes) = *self
            .audio_cache_stats
            .get_or_insert_with(|| audio::cache_stats(&cache_dir));
        let note = if cached_files > 0 {
            let size = if cached_bytes >= 1024 * 1024 {
                format!("{:.1} MiB", cached_bytes as f64 / (1024. * 1024.))
            } else {
                format!("{:.0} KiB", (cached_bytes as f64 / 1024.).max(1.))
            };
            format!(
                "Edge TTS uses an online Japanese neural voice  ·  {cached_files} cached ({size})"
            )
        } else {
            "Edge TTS uses an online Japanese neural voice.".to_owned()
        };
        fit(
            ui,
            rect(p + vec2(0., 88.), r.width() - 48., 28.),
            &note,
            font(15.),
            MUTED,
        );
        if cached_files > 0
            && button(
                ui,
                rect(r.right_top() + vec2(-188., 44.), 164., 38.),
                "Clear audio cache",
                None,
                Outline,
            )
        {
            match audio::clear_cache(&cache_dir) {
                Ok(()) => {
                    self.audio_cache_stats = Some((0, 0));
                    self.notify("Audio cache cleared");
                }
                Err(err) => self.notify(format!("Could not clear audio cache — {err}")),
            }
        }
        ui.add_space(16.);
        let r = row(ui, 114.);
        panel(ui, r);
        let p = r.min + vec2(24., 0.);
        text(ui, p + vec2(0., 25.), "Sentence practice", bold(19.), INK);
        if sentence_quiz::check_toggle(
            ui,
            rect(p + vec2(0., 40.), 200., 32.),
            &mut self.library.automatic_check,
        ) {
            self.save();
        }
        fit(
            ui,
            rect(p + vec2(0., 74.), r.width() - 48., 28.),
            "Check submitted answers against saved examples. You can accept other valid answers.",
            font(15.),
            MUTED,
        );
        ui.add_space(16.);
        let r = row(ui, 118.);
        panel(ui, r);
        let p = r.min + vec2(24., 0.);
        text(ui, p + vec2(0., 25.), "Handwriting", bold(19.), INK);
        let mut enabled = !self.library.handwriting.disabled;
        if check_box(
            ui,
            rect(p + vec2(0., 40.), 330., 32.),
            &mut enabled,
            "Personalize handwriting matches",
            17.,
        ).changed()
        {
            self.library.handwriting.disabled = !enabled;
            self.save();
        }
        let count = self.library.handwriting.len();
        fit(
            ui,
            rect(p + vec2(0., 76.), r.width() - 48., 28.),
            &format!(
                "Saved shapes in this library · {count}     Turn off to pause learning and use only the shared model."
            ),
            font(15.),
            MUTED,
        );
        if count > 0
            && button(
                ui,
                rect(r.right_top() + vec2(-188., 30.), 164., 40.),
                "Reset handwriting",
                None,
                Outline,
            )
        {
            self.open(Dialog::ResetHandwriting);
        }
    }
    fn artwork(&mut self, ctx: &Context) -> &TextureHandle {
        if self
            .art
            .as_ref()
            .is_some_and(|art| (art.size()[1] > 222) != (ctx.pixels_per_point() > 1.0))
        {
            self.art = None;
        }
        self.art.get_or_insert_with(|| banner_texture(ctx))
    }

    pub(crate) fn banner_id(&self) -> Option<egui::TextureId> {
        // Word details use the same texture with different geometry and backing.
        if self.page == Page::Dictionary && self.trail.is_empty() {
            self.art.as_ref().map(TextureHandle::id)
        } else {
            None
        }
    }

    fn banner(&mut self, ui: &mut Ui, margin: f32) {
        let compact = !self.searched.is_empty();
        let r = row(ui, if compact { 110. } else { 222. });
        let art = self.artwork(ui.ctx());
        let img_width = r.height() * art.aspect_ratio();
        let start = r.right() - img_width;
        ui.painter().rect_filled(r, 0, BG);
        ui.painter().with_clip_rect(r).image(
            art.id(),
            rect(pos2(start, r.top()), img_width, r.height()),
            Rect::from_min_max(Pos2::ZERO, pos2(1., 1.)),
            WHITE,
        );
        let left = r.left_top() + vec2(margin, 0.);
        let w = ((r.width() - margin * 2.) * 0.54).min(600.);
        if !compact {
            text(
                ui,
                left + vec2(0., 31.),
                "Japanese Dictionary",
                title(if w < 430. { 31. } else { 37. }),
                INK,
            );
        }
        let search = rect(left + vec2(0., if compact { 8. } else { 94. }), w, 58.);
        ui.painter().rect_filled(
            search.translate(vec2(0., 3.)),
            11,
            Color32::from_black_alpha(12),
        );
        let id = Id::unique("query");
        let focused = ui.memory(|m| m.has_focus(id));
        ui.painter().rect(
            search,
            11,
            WHITE,
            Stroke::new(1., if focused { RED } else { rgb(214, 208, 197) }),
            StrokeKind::Inside,
        );
        icon(
            ui,
            Icon::Search,
            search.left_center() + vec2(26., 0.),
            22.,
            MUTED,
        );
        let submit = rect(search.right_top() + vec2(-105., 7.), 98., 44.);
        let wide = w >= 520.;
        let pen_width = if wide { 140. } else { 40. };
        let pen = rect(submit.min - vec2(pen_width + 6., 0.), pen_width, 44.);
        let clear = rect(pen.min + vec2(-35., 5.), 32., 34.);
        let edit_rect = rect(
            search.min + vec2(48., 5.),
            (if self.query.is_empty() {
                pen.left()
            } else {
                clear.left()
            }) - search.left()
                - 51.,
            48.,
        );
        let submit_key =
            focused && ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, Key::Enter));
        // The banner already reserved its full height. Keep the editor's
        // scroll area from moving the page cursor back above the tabs.
        let mut editor = ui.new_child(UiBuilder::new().max_rect(edit_rect));
        editor.shrink_clip_rect(edit_rect);
        let edit = ScrollArea::vertical()
            .id_salt("query scroll")
            .min_scrolled_height(edit_rect.height())
            .auto_shrink([false, false])
            .show(&mut editor, |ui| {
                ui.add(
                    TextEdit::multiline(&mut self.query)
                        .min_size(vec2(0., edit_rect.height()))
                        .desired_rows(1)
                        .desired_width(f32::INFINITY)
                        .return_key(egui::KeyboardShortcut::new(egui::Modifiers::SHIFT, Key::Enter))
                        .id(id)
                        .char_limit(input::QUERY_LIMIT)
                        .frame(Frame::NONE)
                        .font(font(17.))
                        .align(egui::Align2::LEFT_CENTER)
                        .hint_text(
                            egui::RichText::new(self.lookup.mode.hint(edit_rect.width()))
                                .font(font(16.))
                                .color(MUTED),
                        ),
                )
            })
            .inner
            .on_hover_text("Ctrl+K to focus · Shift+Enter for a line break");
        if self.dialog.is_none() && ui.input(|i| i.modifiers.command && i.key_pressed(Key::K)) {
            edit.request_focus();
        }
        if !self.query.is_empty() && button(ui, clear, "", Some(Icon::Close), Plain) {
            self.clear();
            edit.request_focus();
        }
        let write = hit(ui, pen).on_hover_text("Handwriting (F1) · Draw kanji or kana");
        let color = hover_color(&write, MUTED, RED);
        ui.painter()
            .rect_filled(pen, 8, hover_color(&write, BG, PALE));
        icon(
            ui,
            Icon::Pen,
            pen.center() - vec2(if wide { 46. } else { 0. }, 0.),
            19.,
            color,
        );
        if wide {
            center(
                ui,
                pen.center() + vec2(13., 0.),
                "Handwriting",
                bold(14.5),
                color,
            );
        }
        let shortcut = |ui: &mut Ui, key| {
            ui.input_mut(|i| i.consume_key(egui::Modifiers::NONE, key))
        };
        if write.clicked() || (self.dialog.is_none() && shortcut(ui, Key::F1)) {
            let pad = handwriting::Pad::new(ui.ctx(), self.query.clone());
            self.open(Dialog::Handwriting(Box::new(pad)));
        }
        if button(ui, submit, "Search", None, Primary) || submit_key {
            self.search(ui.ctx());
        }
        let y = left.y + if compact { 73. } else { 166. };
        self.search_tabs(ui, pos2(left.x, y));
        let tools_left = left.x + (w - 308.).max(278.);
        let ocr = rect(pos2(tools_left + 248., y), 60., 32.);
        if ui.rect_contains_pointer(ocr) {
            egui::Tooltip::always_open(
                ui.ctx().clone(),
                ui.layer_id(),
                ui.scope_id().with("ocr_hint"),
                ocr,
            )
            .show(|ui| {
                ui.label("OCR (Ctrl+O)");
            });
        }
        if button(ui, ocr, "OCR", None, Outline) {
            self.open(Dialog::Scan(Box::default()));
        }
        for (offset, width, glyph, label, tab) in [
            (0., 124., "あ", "Kana chart", charts::Tab::Kana),
            (132., 108., "部", "Radicals", charts::Tab::Radicals),
        ] {
            let r = rect(pos2(tools_left + offset, y), width, 32.);
            let response = hit(ui, r);
            ui.painter().rect(
                r,
                8,
                hover_color(&response, WHITE, PALE),
                Stroke::new(1., hover_color(&response, LINE, RED)),
                StrokeKind::Inside,
            );
            center(ui, r.left_center() + vec2(19., 0.), glyph, jp(18.), RED);
            text(ui, r.left_center() + vec2(35., 0.), label, bold(14.), INK);
            let key = match tab {
                charts::Tab::Kana => Key::F2,
                charts::Tab::Radicals => Key::F3,
            };
            if response.on_hover_text(format!("{label} ({key:?})")).clicked()
                || (self.dialog.is_none() && shortcut(ui, key))
            {
                self.open(Dialog::Charts(charts::Charts::new(
                    ui.ctx(),
                    tab,
                    self.query.clone(),
                )));
            }
        }
        if !compact && w >= 340. {
            let mut x = text(ui, left + vec2(0., 70.), "Try", bold(14.), MUTED).right() + 9.;
            for term in self.lookup.mode.suggestions() {
                let w = ui
                    .painter()
                    .layout_no_wrap(term.into(), font(14.), INK)
                    .size()
                    .x
                    + 25.;
                if x + w > search.right() + 1. {
                    break;
                }
                let chip = rect(pos2(x, left.y + 56.), w, 28.);
                let response = hit(ui, chip);
                ui.painter().rect(
                    chip,
                    14,
                    hover_color(&response, Color32::from_white_alpha(135), WHITE),
                    Stroke::new(1., Color32::from_black_alpha(21)),
                    StrokeKind::Inside,
                );
                center(ui, chip.center(), term, font(14.), INK);
                if response.clicked() {
                    self.query = term.into();
                    self.search(ui.ctx());
                }
                x += w + 9.;
            }
        }
    }
    fn home_feature(&mut self, primary: &mut Ui, w: f32) {
        const SECONDS_PER_DAY: u64 = 86_400;
        let elapsed = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default()
            .as_secs();
        let day = elapsed / SECONDS_PER_DAY;
        primary.ctx().request_repaint_after(Duration::from_secs(
            SECONDS_PER_DAY - elapsed % SECONDS_PER_DAY,
        ));
        if self.feature_day != Some(day) {
            self.feature_day = Some(day);
            self.featured_words.clear();
            self.feature = 0;
            self.pending_featured = Some(dictionary::fetch_featured(day, primary.ctx().clone()));
        }
        if let Some(pending) = &self.pending_featured {
            match pending.try_recv() {
                Ok(words) => {
                    self.featured_words = words;
                    self.pending_featured = None;
                }
                Err(std::sync::mpsc::TryRecvError::Disconnected) => {
                    self.pending_featured = None;
                }
                Err(std::sync::mpsc::TryRecvError::Empty) => {}
            }
        }
        let head = row(primary, 34.);
        icon(
            primary,
            Icon::Sun,
            head.left_center() + vec2(12., 0.),
            24.,
            RED,
        );
        let action = rect(head.right_top() - vec2(133., 0.), 133., 34.);
        if self.featured_words.len() > 1
            && button(primary, action, "Another word", Some(Icon::Shuffle), Plain)
        {
            self.feature = (self.feature + 1) % self.featured_words.len();
        } else if self.featured_words.is_empty()
            && self.pending_featured.is_none()
            && button(primary, action, "Retry", None, Plain)
        {
            self.pending_featured = Some(dictionary::fetch_featured(day, primary.ctx().clone()));
        }
        let heading = if self.feature == 0 {
            "Word of the day"
        } else {
            "Featured word"
        };
        text(
            primary,
            head.left_center() + vec2(34., 0.),
            heading,
            bold(22.),
            INK,
        );
        primary.add_space(16.);
        let Some((word, example)) = self.featured_words.get(self.feature).cloned() else {
            let card = row(primary, 199.);
            panel(primary, card);
            let message = if self.pending_featured.is_some() {
                "Loading words from Jisho…"
            } else {
                "Featured words are unavailable from Jisho."
            };
            fit(
                primary,
                card.shrink2(vec2(27., 0.)),
                message,
                font(16.),
                MUTED,
            );
            return;
        };
        let sentence_width = (w - 82.).max(1.);
        let sentence_layout = example.as_ref().map(|[sentence, _, _]| {
            let mut sentence_font = font(20.);
            let width = primary
                .painter()
                .layout_no_wrap(sentence.clone(), sentence_font.clone(), INK)
                .size()
                .x;
            if width > sentence_width {
                sentence_font.size = (sentence_font.size * sentence_width / width).max(13.);
            }
            self.sentence_links.layout(
                primary,
                sentence,
                sentence_font,
                sentence_width,
                Some(&word),
            )
        });
        let card = row(
            primary,
            sentence_layout
                .as_ref()
                .map_or(199., |layout| 305. + layout.size.y),
        );
        panel(primary, card);
        let p = card.min + vec2(27., 0.);
        let word_width = (card.width() - 220.).max(100.);
        let size = (word_width / word.term.chars().count() as f32).clamp(18., 48.);
        let word_hit = hit(
            primary,
            rect(
                p + vec2(0., 13.),
                (word.term.chars().count() as f32 * size).min(word_width),
                108.,
            ),
        )
        .on_hover_text("Open word page");
        let word_rect = furigana(
            primary,
            rect(p + vec2(0., 12.), word_width, 110.),
            &word.term,
            &word.reading,
            size,
            hover_color(&word_hit, INK, RED),
            FuriganaLayout::Headword,
        );
        if word_hit.clicked() {
            self.show_word(word.clone());
        }
        if button(
            primary,
            rect(
                pos2(
                    word_rect.right().min(p.x + word_width) + 9.,
                    word_rect.center().y - 16.,
                ),
                32.,
                32.,
            ),
            "",
            Some(self.copy_icon("word", &word.term)),
            Plain,
        ) {
            self.copy_word_dialog(&word.term, &word.reading);
        }
        self.add_button(primary, card.right_top() + vec2(-149., 28.), &word);
        let mut meaning_x = p.x;
        if !word.kind.is_empty() {
            let label_width = primary
                .painter()
                .layout_no_wrap(word.kind.clone(), bold(14.), GREEN)
                .size()
                .x;
            let tag = rect(
                p + vec2(0., 144.),
                (label_width + 16.).min((card.width() - 54.) * 0.42),
                27.,
            );
            primary.painter().rect_filled(tag, 6, rgb(228, 242, 236));
            fit(
                primary,
                tag.shrink2(vec2(8., 0.)),
                &word.kind,
                bold(14.),
                GREEN,
            );
            meaning_x = tag.right() + 14.;
        }
        fit(
            primary,
            rect(
                pos2(meaning_x, p.y + 141.),
                card.right() - 27. - meaning_x,
                33.,
            ),
            &word.meanings[0],
            font(18.),
            INK,
        );
        text(primary, p + vec2(0., 184.), "Jisho.org", font(13.), MUTED);
        let (Some([sentence, translation, credit]), Some(sentence_layout)) =
            (example.as_ref(), sentence_layout)
        else {
            return;
        };
        line(
            primary,
            p + vec2(0., 199.),
            card.right_top() + vec2(-27., 199.),
        );
        let label = text(
            primary,
            p + vec2(0., 228.),
            "Example sentence",
            bold(14.5),
            MUTED,
        );
        if !credit.is_empty() {
            primary
                .interact(
                    label,
                    Id::unique("featured example credit"),
                    egui::Sense::hover(),
                )
                .on_hover_text(format!("Tatoeba {credit} · CC BY 2.0 FR"));
        }
        let sentence_area = rect(p + vec2(0., 245.), sentence_width, sentence_layout.size.y);
        if let Some(word) =
            self.sentence_links
                .paint(primary, sentence_area.min, &sentence_layout, sentence_area)
        {
            self.show_word(word);
        }
        self.sentence_speaker(
            primary,
            rect(
                pos2(
                    p.x + sentence_layout.size.x.min(sentence_width) + 5.,
                    sentence_area.top() + sentence_layout.first_base_center() - 15.,
                ),
                29.,
                30.,
            ),
            sentence,
        );
        fit(
            primary,
            rect(pos2(p.x, sentence_area.bottom() + 4.), w - 48., 36.),
            translation,
            font(16.),
            MUTED,
        );
    }
    fn home(&mut self, ui: &mut Ui) {
        let width = ui.available_width();
        let gap = if width < 900. { 20. } else { 32. };
        let w = (width - gap) * 0.615;
        let area = row(ui, 391.);
        let mut primary = ui.new_child(UiBuilder::new().max_rect(rect(area.min, w, area.height())));
        let mut side = ui.new_child(UiBuilder::new().max_rect(rect(
            area.min + vec2(w + gap, 0.),
            width - w - gap,
            area.height(),
        )));
        self.home_feature(&mut primary, w);
        let head = row(&mut side, 34.);
        icon(
            &side,
            Icon::Lists,
            head.left_center() + vec2(12., 0.),
            22.,
            RED,
        );
        text(
            &side,
            head.left_center() + vec2(34., 0.),
            "My lists",
            bold(22.),
            INK,
        );
        let view = rect(head.right_top() - vec2(87., 0.), 87., 34.);
        let res = hit(&mut side, view);
        text(
            &side,
            view.left_center() + vec2(6., 0.),
            "View all",
            bold(15.),
            RED,
        );
        icon(
            &side,
            Icon::Arrow,
            view.right_center() - vec2(11., 0.),
            17.,
            RED,
        );
        if res.clicked() {
            self.go(Page::Lists);
        }
        side.add_space(16.);
        let card = row(&mut side, 270.);
        panel(&side, card);
        for i in 0..self.library.lists.len().min(3) {
            let r = rect(card.min + vec2(1., i as f32 * 90.), card.width() - 2., 90.);
            if i > 0 {
                line(&side, r.min + vec2(20., 0.), r.right_top() - vec2(20., 0.));
            }
            if self.list_row(&mut side, r, i, false) {
                self.go(Page::List(i));
            }
        }
        if self.library.lists.len() < 3 {
            let r = rect(
                card.min + vec2(15., 20. + self.library.lists.len() as f32 * 90.),
                card.width() - 30.,
                48.,
            );
            if button(&mut side, r, "Create a list", Some(Icon::Plus), Outline) {
                self.open(Dialog::Name(None, None));
            }
        }
        side.add_space(17.);
        let quiz = row(&mut side, 54.);
        if button(
            &mut side,
            quiz,
            "Learning dashboard",
            Some(Icon::Dashboard),
            Primary,
        ) {
            self.go(Page::Dashboard);
        }
        ui.add_space((primary.min_rect().bottom() - area.bottom()).max(0.));
        if !self.library.recent.is_empty() {
            ui.add_space(20.);
            let head = row(ui, 32.);
            text(ui, head.left_center(), "Recent searches", bold(17.), INK);
            let mut x = head.left() + 150.;
            for (q, _) in self.library.recent.iter().take(6) {
                let label = search_label(ui, q, bold(14.5), 240.);
                let w = ui
                    .painter()
                    .layout_no_wrap(label.clone(), bold(14.5), INK)
                    .size()
                    .x
                    + 30.;
                if x + w > head.right() {
                    break;
                }
                if button(ui, rect(pos2(x, head.top()), w, 32.), &label, None, Outline) {
                    self.query = q.clone();
                    self.lookup.mode = search::Mode::Words;
                    self.search(ui.ctx());
                    break;
                }
                x += w + 8.;
            }
        }
    }
    fn add_button(&mut self, ui: &mut Ui, pos: Pos2, word: &Word) {
        let saved = self
            .library
            .lists
            .iter()
            .any(|l| l.words.iter().any(|w| w.same(word)));
        let (label, i) = if saved {
            ("Saved", Icon::Check)
        } else {
            ("Add to list", Icon::Plus)
        };
        if button(ui, rect(pos, 125., 37.), label, Some(i), Outline) {
            self.open(Dialog::Save(word.clone()));
        }
    }
}
