use super::*;
use egui::{Event, Modifiers, PointerButton, RawInput};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};

fn frame(ctx: &Context, app: &mut App, width: usize, height: usize, events: Vec<Event>) {
    render_frame(ctx, app, width, height, events)
        .textures_delta
        .clear();
}
fn render_frame(
    ctx: &Context,
    app: &mut App,
    width: usize,
    height: usize,
    events: Vec<Event>,
) -> egui::FullOutput {
    ctx.run_ui(
        RawInput {
            screen_rect: Some(rect(Pos2::ZERO, width as f32, height as f32)),
            events,
            ..Default::default()
        },
        |ui| app.ui(ui),
    )
}
fn click(ctx: &Context, app: &mut App, x: f32, y: f32) {
    let pos = pos2(x, y);
    for pressed in [true, false] {
        frame(
            ctx,
            app,
            1180,
            780,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::default(),
                },
            ],
        );
    }
    for _ in 0..2 {
        frame(ctx, app, 1180, 780, vec![]);
    }
}

fn visible_text(output: &egui::FullOutput, label: &str) -> Option<Rect> {
    output.shapes.iter().find_map(|shape| {
        if let egui::Shape::Text(text) = &shape.shape
            && text.galley.text() == label
            && shape.clip_rect.intersects(text.visual_bounding_rect())
        {
            Some(text.visual_bounding_rect())
        } else {
            None
        }
    })
}

#[test]
fn conjugations_open_search_and_close() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx, tmp.path().join("test.json"));
    app.show_word(crate::reference::local_matches("食べる").remove(0));
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    let button = visible_text(&output, "View conjugations").unwrap().center();
    assert!(visible_text(&output, "食べます").is_none());
    output.textures_delta.clear();
    click(&ctx, &mut app, button.x, button.y);

    assert!(matches!(app.dialog, Some(Dialog::Conjugations)));
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "Dictionary form").is_some());
    assert!(visible_text(&output, "食べます").is_some());
    output.textures_delta.clear();
    let resize_id =
        Id::unique(("conjugation dialog size", app.trail[0].id)).with("__resize_corner");
    let corner = ctx.read_response(resize_id).unwrap().rect.center();
    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![
            Event::PointerMoved(corner),
            Event::PointerButton {
                pos: corner,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Modifiers::default(),
            },
        ],
    );
    let smaller = corner - vec2(100., 70.);
    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![Event::PointerMoved(smaller)],
    );
    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![Event::PointerButton {
            pos: smaller,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::default(),
        }],
    );
    frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(ctx.read_response(resize_id).unwrap().rect.center().x < corner.x - 10.);
    assert!(matches!(app.dialog, Some(Dialog::Conjugations)));

    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![
            Event::PointerMoved(pos2(590., 390.)),
            Event::MouseWheel {
                unit: egui::MouseWheelUnit::Point,
                delta: vec2(0., -2000.),
                phase: egui::TouchPhase::Move,
                source: egui::MouseWheelSource::Unknown,
                modifiers: Modifiers::default(),
            },
        ],
    );
    for _ in 0..30 {
        frame(&ctx, &mut app, 1180, 780, vec![]);
    }
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "Dictionary form").is_none());
    assert!(visible_text(&output, "Modern Japanese").is_some());
    let search = visible_text(&output, "Search forms, readings or usage…")
        .unwrap()
        .center();
    output.textures_delta.clear();
    click(&ctx, &mut app, search.x, search.y);
    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![Event::Text("たべました".into())],
    );
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "食べました").is_some());
    assert!(visible_text(&output, "食べます").is_none());
    let language = visible_text(&output, "All").unwrap().center();
    output.textures_delta.clear();
    click(&ctx, &mut app, language.x, language.y);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    let kansai = visible_text(&output, "Kansai Japanese").unwrap().center();
    output.textures_delta.clear();
    click(&ctx, &mut app, kansai.x, kansai.y);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "No conjugations match your search.").is_some());
    assert!(visible_text(&output, "食べました").is_none());
    let language = visible_text(&output, "Kansai Japanese").unwrap().center();
    output.textures_delta.clear();
    click(&ctx, &mut app, language.x, language.y);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    let modern = visible_text(&output, "Modern Japanese").unwrap().center();
    output.textures_delta.clear();
    click(&ctx, &mut app, modern.x, modern.y);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "食べました").is_some());
    let category = visible_text(&output, "All forms").unwrap().center();
    output.textures_delta.clear();
    click(&ctx, &mut app, category.x, category.y);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    let negative = visible_text(&output, "Negative").unwrap().center();
    output.textures_delta.clear();
    click(&ctx, &mut app, negative.x, negative.y);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "No conjugations match your search.").is_some());
    let clear = visible_text(&output, "Clear").unwrap().center();
    output.textures_delta.clear();
    click(&ctx, &mut app, clear.x, clear.y);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "食べない").is_some());
    output.textures_delta.clear();

    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }],
    );
    assert!(app.dialog.is_none());
    assert_eq!(app.trail.len(), 1);
}

#[test]
fn render() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx, tmp.path().join("test.json"));
    app.feature = 0;
    app.library.animations = false;
    set_animations(&ctx, false);
    let mut renderer = EguiSoftwareRender::new(ColorFieldOrder::Rgba);
    for (name, width, height) in [
        ("home", 1180, 780),
        ("small", 760, 600),
        ("lists", 1180, 780),
        ("quiz", 1180, 780),
        ("save", 1180, 780),
        ("results", 1180, 780),
        ("deconjugation", 1180, 780),
        ("deconjugation_small", 760, 540),
        ("detail", 1180, 780),
        ("detail_small", 760, 650),
        ("detail_home", 1180, 780),
        ("detail_thanks", 1180, 780),
        ("detail_full", 1180, 1360),
        ("conjugations", 1180, 780),
        ("conjugations_small", 760, 540),
        ("settings", 1180, 780),
        ("settings_small", 760, 540),
    ] {
        match name {
            "settings" | "settings_small" => {
                app.dialog = None;
                app.go(Page::Settings);
            }
            "detail" => {
                let mut word = crate::reference::local_matches("食べる").remove(0);
                word.jlpt = "N5".into();
                app.show_word(word);
            }
            "detail_home" => {
                app.clear();
                app.go(Page::Dictionary);
                app.show_word(data::featured()[0].0.clone());
            }
            "detail_thanks" => {
                app.go(Page::Dictionary);
                let word = crate::reference::local_matches("有難う")
                    .into_iter()
                    .find(|word| word.term == "有難う" && word.reading == "ありがとう")
                    .unwrap();
                app.show_word(word);
            }
            "detail_full" => {
                app.go(Page::Dictionary);
                app.show_word(crate::reference::local_matches("食べる").remove(0));
            }
            "conjugations" | "conjugations_small" => {
                app.go(Page::Dictionary);
                app.show_word(crate::reference::local_matches("食べる").remove(0));
                app.open(Dialog::Conjugations);
            }
            "lists" => app.go(Page::List(1)),
            "quiz" => {
                app.go(Page::Quiz);
                app.quiz = Some(Quiz::new(
                    "Food & drink".into(),
                    app.library.lists[1].words.clone(),
                ));
            }
            "save" => {
                app.go(Page::Dictionary);
                app.open(Dialog::Save(data::featured()[0].0.clone()));
            }
            "results" => {
                app.dialog = None;
                app.searched = "猫".into();
                app.query = "猫".into();
                app.source = "Local results".into();
                app.results = app.library.local("猫");
            }
            "deconjugation" | "deconjugation_small" => {
                app.searched = "取り戻せなかった".into();
                app.query = app.searched.clone();
                app.results = crate::reference::deinflected_matches(&app.searched);
            }
            _ => {}
        }
        let mut pixels = vec![[0u8; 4]; width * height];
        for _ in 0..if name == "save" { 15 } else { 3 } {
            let mut out = render_frame(&ctx, &mut app, width, height, vec![]);
            let shapes = ctx.tessellate(out.shapes, out.pixels_per_point);
            renderer.render(
                &mut BufferMutRef::new(&mut pixels, width, height),
                &shapes,
                &out.textures_delta,
                out.pixels_per_point,
            );
            out.textures_delta.clear();
        }
        if name.starts_with("conjugations") {
            assert!(
                pixels
                    .iter()
                    .any(|p| p[0] > 245 && p[1] > 245 && p[2] > 245)
            );
            assert!(pixels.iter().any(|p| p[0] < 80 && p[1] < 80 && p[2] < 80));
        } else {
            assert!(pixels.iter().any(|p| p[0] > 170 && p[1] < 110));
        }
        if std::env::var_os("KOTOBA_PREVIEWS").is_some() {
            image::save_buffer(
                format!("target/{name}.png"),
                bytemuck::cast_slice(&pixels),
                width as u32,
                height as u32,
                image::ColorType::Rgba8,
            )
            .unwrap();
        }
    }
}
#[test]
fn add_from_home() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = tmp.path().join("test.json");
    let mut app = App::new(&ctx, path.clone());
    app.feature = 0;
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click(&ctx, &mut app, 585., 418.);
    assert!(matches!(app.dialog, Some(Dialog::Save(_))));
    click(&ctx, &mut app, 500., 370.);
    assert!(app.dialog.is_none());
    assert!(
        Library::load(&path)
            .unwrap()
            .lists
            .iter()
            .any(|l| l.words.iter().any(|w| w.term == "木漏れ日"))
    );
}

#[test]
fn animations_settle_and_can_be_disabled() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = tmp.path().join("library.json");
    let mut app = App::new(&ctx, path.clone());
    let repaint = |app: &mut App| {
        let mut output = render_frame(&ctx, app, 1180, 780, vec![]);
        output.textures_delta.clear();
        output.viewport_output[&egui::ViewportId::ROOT].repaint_delay
    };
    for _ in 0..5 {
        repaint(&mut app);
    }
    app.go(Page::Settings);
    assert_eq!(repaint(&mut app), Duration::ZERO);
    for _ in 0..20 {
        repaint(&mut app);
    }
    assert_eq!(repaint(&mut app), Duration::MAX);
    click(&ctx, &mut app, 75., 430.);
    assert!(!Library::load(&path).unwrap().animations);
    assert_eq!(ctx.global_style().animation_time, 0.);
    assert_eq!(entrance(&ctx, "test", true, 0.18), 1.);

    app.go(Page::Dictionary);
    app.searched = "test".into();
    let (_sender, receiver) = std::sync::mpsc::channel();
    app.pending = Some(receiver);
    for _ in 0..5 {
        repaint(&mut app);
    }
    assert_eq!(repaint(&mut app), Duration::MAX);
    app.go(Page::Settings);
    repaint(&mut app);
    click(&ctx, &mut app, 75., 430.);
    assert!(Library::load(&path).unwrap().animations);
    app.go(Page::Dictionary);
    for _ in 0..20 {
        repaint(&mut app);
    }
    assert_eq!(repaint(&mut app), Duration::ZERO);
    app.pending = None;
    for _ in 0..5 {
        repaint(&mut app);
    }
    assert_eq!(repaint(&mut app), Duration::MAX);
}

#[test]
fn romaji_setting_persists() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = tmp.path().join("library.json");
    let mut app = App::new(&ctx, path.clone());
    assert!(app.library.show_romaji);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click(&ctx, &mut app, 900., 35.);
    assert_eq!(app.page, Page::Settings);
    click(&ctx, &mut app, 75., 228.);
    assert!(!app.library.show_romaji);
    assert!(!Library::load(&path).unwrap().show_romaji);
    app.go(Page::Dictionary);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let app = App::new(&ctx, path);
    assert!(!app.library.show_romaji);
}

#[test]
fn tts_layers_setting_persists() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = tmp.path().join("library.json");
    let mut app = App::new(&ctx, path.clone());
    app.go(Page::Settings);
    app.library.animations = false;
    set_animations(&ctx, false);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    let choice = visible_text(&output, audio::TtsLayers::Automatic.label())
        .unwrap()
        .center();
    click(&ctx, &mut app, choice.x, choice.y);
    let output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    let choice = visible_text(&output, audio::TtsLayers::EdgeOnly.label())
        .unwrap()
        .center();
    click(&ctx, &mut app, choice.x, choice.y);
    assert_eq!(app.library.tts_layers, audio::TtsLayers::EdgeOnly);
    assert_eq!(
        Library::load(&path).unwrap().tts_layers,
        audio::TtsLayers::EdgeOnly
    );
}

#[test]
fn example_sentence_speakers_are_clickable() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx, tmp.path().join("library.json"));
    app.library.tts_layers = audio::TtsLayers::JishoOnly;
    app.library.animations = false;
    set_animations(&ctx, false);
    app.feature = 0;
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let deadline = Instant::now() + Duration::from_secs(5);
    let sentence = loop {
        let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
        output.textures_delta.clear();
        let sentence = visible_text(&output, data::featured()[0].1).unwrap();
        if output.shapes.iter().any(|shape| {
            if let egui::Shape::Text(text) = &shape.shape {
                let bounds = text.visual_bounding_rect();
                text.galley.text() == "こも"
                    && bounds.bottom() <= sentence.top() + 2.
                    && bounds.left() >= sentence.left() - 2.
                    && bounds.right() < sentence.right()
                    && bounds.center().y > sentence.top() - 30.
            } else {
                false
            }
        }) {
            break sentence;
        }
        assert!(
            Instant::now() < deadline,
            "Sentence furigana did not appear automatically"
        );
        std::thread::sleep(Duration::from_millis(10));
    };
    click(&ctx, &mut app, sentence.right() + 19., sentence.center().y);
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|(message, _)| message.contains("Sentence playback requires"))
    );
    app.toast = None;
    app.show_word(crate::reference::local_matches("食べる").remove(0));
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    output.textures_delta.clear();
    let sentence = visible_text(&output, "もっと果物を食べるべきです。").unwrap();
    click(&ctx, &mut app, sentence.right() + 19., sentence.center().y);
    assert!(
        app.toast
            .as_ref()
            .is_some_and(|(message, _)| message.contains("Sentence playback requires"))
    );
    assert!(app.pronunciation.is_none());
}

#[test]
fn featured_sentence_word_preview_and_navigation() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx, tmp.path().join("library.json"));
    app.library.animations = false;
    set_animations(&ctx, false);
    let mut style = (*ctx.global_style()).clone();
    style.interaction.tooltip_delay = 0.;
    style.interaction.show_tooltips_only_when_still = false;
    ctx.set_global_style(style);
    app.feature = 0;
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    output.textures_delta.clear();
    let sentence = visible_text(&output, data::featured()[0].1).unwrap();
    let pointer = pos2(sentence.left() + 10., sentence.center().y);
    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![Event::PointerMoved(pointer)],
    );
    let deadline = Instant::now() + Duration::from_secs(5);
    loop {
        let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
        output.textures_delta.clear();
        if visible_text(&output, "Click to open word page").is_some() {
            break;
        }
        assert!(Instant::now() < deadline, "Word preview did not appear");
        std::thread::sleep(Duration::from_millis(10));
    }
    click(&ctx, &mut app, pointer.x, pointer.y);
    assert_eq!(app.trail.len(), 1);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    output.textures_delta.clear();
    assert!(visible_text(&output, "Meanings & examples").is_some());
}

#[test]
fn navigate_and_restore() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx, tmp.path().join("library.json"));
    app.feature = 0;
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click(&ctx, &mut app, 137., 420.);
    assert_eq!(app.trail.len(), 1);
    click(&ctx, &mut app, 844., 387.);
    click(&ctx, &mut app, 920., 708.);
    assert_eq!(app.trail.len(), 2);
    click(&ctx, &mut app, 98., 113.);
    assert_eq!(app.trail.len(), 1);
    click(&ctx, &mut app, 98., 113.);
    assert!(app.trail.is_empty());
    app.go(Page::List(1));
    app.filter = "食べ".into();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click(&ctx, &mut app, 100., 328.);
    assert_eq!(app.trail.len(), 1);
    click(&ctx, &mut app, 105., 112.);
    assert_eq!(app.page, Page::List(1));
    assert_eq!(app.filter, "食べ");
    assert!(app.trail.is_empty());
}

#[test]
fn return_to_scrolled_results() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx, tmp.path().join("library.json"));
    app.query = "words".into();
    app.searched = app.query.clone();
    app.results = app.library.lists[0].words.clone();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let wheel = Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0., -510.),
        phase: egui::TouchPhase::Move,
        source: egui::MouseWheelSource::Unknown,
        modifiers: Modifiers::default(),
    };
    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![Event::PointerMoved(pos2(510., 485.)), wheel],
    );
    for _ in 0..65 {
        frame(&ctx, &mut app, 1180, 780, vec![]);
    }
    click(&ctx, &mut app, 126., 324.);
    assert_eq!(app.trail.len(), 1);
    let first = app.trail[0].id;
    click(&ctx, &mut app, 105., 110.);
    assert_eq!(app.query, "words");
    click(&ctx, &mut app, 126., 324.);
    assert!(app.trail[0].id > first);
    click(&ctx, &mut app, 1072., 108.);
    assert!(matches!(&app.dialog,Some(Dialog::Save(w)) if w.term=="学校"));
}

#[test]
fn make_list_and_finish_quiz() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = tmp.path().join("test.json");
    let mut app = App::new(&ctx, path.clone());
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click(&ctx, &mut app, 610., 35.);
    assert!(matches!(app.page, Page::Lists));
    click(&ctx, &mut app, 1070., 122.);
    assert!(matches!(app.dialog, Some(Dialog::Name(None, None))));
    click(&ctx, &mut app, 450., 388.);
    frame(&ctx, &mut app, 1180, 780, vec![Event::Text("Pets".into())]);
    click(&ctx, &mut app, 590., 446.);
    assert_eq!(app.library.lists[0].name, "Pets");
    click(&ctx, &mut app, 918., 172.);
    assert!(matches!(app.dialog, Some(Dialog::Manual(0, None))));
    for (y, value) in [(326., "犬"), (382., "いぬ"), (438., "Dog")] {
        click(&ctx, &mut app, 450., y);
        frame(&ctx, &mut app, 1180, 780, vec![Event::Text(value.into())]);
    }
    click(&ctx, &mut app, 580., 507.);
    assert_eq!(app.library.lists[0].words[0].term, "犬");
    click(&ctx, &mut app, 1061., 333.);
    assert!(matches!(app.dialog, Some(Dialog::Manual(0, Some(0)))));
    assert_eq!(app.fields[2], "Dog");
    app.fields[2] = "A dog".to_owned();
    click(&ctx, &mut app, 580., 507.);
    click(&ctx, &mut app, 1070., 171.);
    let answer = app.quiz.as_ref().unwrap().questions[0].answer;
    click(&ctx, &mut app, 510., 405. + 67. * answer as f32);
    assert_eq!(app.quiz.as_ref().unwrap().score(), 1);
    click(&ctx, &mut app, 1060., 668.);
    let saved = Library::load(&path).unwrap();
    assert_eq!((saved.quizzes, saved.correct, saved.answered), (1, 1, 1));
    assert_eq!(saved.lists[0].words[0].meanings[0], "A dog");
}

#[test]
fn offline_lookup_and_save() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = tmp.path().join("test.json");
    let mut app = App::new(&ctx, path.clone());
    app.query = "sakura".into();
    app.searched = app.query.clone();
    app.results = app.library.local(&app.query);
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending = Some(rx);
    tx.send(Err("offline".to_owned())).unwrap();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    assert_eq!(app.results[0].term, "桜");
    assert!(app.source.contains("Local"));
    click(&ctx, &mut app, 1060., 322.);
    assert!(matches!(app.dialog, Some(Dialog::Save(_))));
    click(&ctx, &mut app, 500., 370.);
    assert_eq!(Library::load(&path).unwrap().lists[0].words[0].term, "桜");
}

#[test]
fn inflected_results_arrive_before_network_response() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx, tmp.path().join("test.json"));
    app.searched = "食べました".into();
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending = Some(rx);
    tx.send(Ok((
        crate::reference::deinflected_matches(&app.searched),
        false,
    )))
    .unwrap();
    app.poll();
    assert!(app.results.iter().any(|word| word.term == "食べる"));
    assert!(app.pending.is_some());
    tx.send(Err("offline".into())).unwrap();
    app.poll();
    assert!(app.results.iter().any(|word| word.term == "食べる"));
    assert!(app.pending.is_none());
}

#[test]
fn verified_matches_group_other_results_without_hiding_exact_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx, tmp.path().join("test.json"));
    app.searched = "待ってる".into();
    let recovered = crate::reference::deinflected_matches(&app.searched)
        .into_iter()
        .find(|word| word.term == "待つ")
        .unwrap();
    let exact = Word::new("待ってる", "まってる", "Exact headword", "Expression");
    let unrelated = Word::new("別", "べつ", "Unrelated result", "Noun");
    app.results = vec![exact.clone()];
    let (send, receive) = std::sync::mpsc::channel();
    app.pending = Some(receive);
    send.send(Ok((vec![recovered.clone()], false))).unwrap();
    app.poll();
    assert_eq!(app.results[0], recovered);
    send.send(Ok((vec![unrelated.clone(), recovered.clone()], true)))
        .unwrap();
    app.poll();
    assert_eq!(app.results, vec![recovered, exact, unrelated]);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "Exact headword").is_some());
    assert!(visible_text(&output, "Unrelated result").is_none());
    let heading = visible_text(&output, "▸ Other results (1)")
        .unwrap()
        .center();
    output.textures_delta.clear();
    click(&ctx, &mut app, heading.x, heading.y);
    assert!(app.other_results_open);
    let mut output = render_frame(&ctx, &mut app, 1180, 1000, vec![]);
    assert!(visible_text(&output, "Unrelated result").is_some());
    output.textures_delta.clear();
}

#[test]
fn deconjugation_breakdown_is_visible_only_for_matched_entries() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = App::new(&ctx, tmp.path().join("test.json"));
    app.searched = "取り戻せなかった".into();
    let local = crate::reference::deinflected_matches(&app.searched)
        .into_iter()
        .find(|word| word.term == "取り戻す")
        .unwrap();
    let direct = crate::reference::local_matches("取り戻す")
        .into_iter()
        .find(|word| word.same(&local))
        .unwrap();
    app.results = vec![direct.clone()];
    let (send, receive) = std::sync::mpsc::channel();
    app.pending = Some(receive);
    send.send(Ok((vec![local.clone()], false))).unwrap();
    app.poll();
    assert_eq!(app.results.len(), 1);
    assert_eq!(app.results[0].inflection, local.inflection);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    for label in [
        "Matched form · 取り戻せなかった",
        "Potential · Negative · Past",
        "取り戻す → 取り戻せる → 取り戻せない → 取り戻せなかった",
    ] {
        assert!(visible_text(&output, label).is_some(), "Missing {label}");
    }
    output.textures_delta.clear();
    app.show_word(local.clone());
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "Potential · Negative · Past").is_some());
    output.textures_delta.clear();
    app.go(Page::Dictionary);
    app.searched = "取り戻す".into();
    app.results = vec![direct];
    app.pending = None;
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "Potential · Negative · Past").is_none());
    output.textures_delta.clear();

    app.library
        .remember("取り戻せなかった", std::slice::from_ref(&local));
    app.library.save(&app.path).unwrap();
    let mut library = Library::load(&app.path).unwrap();
    assert_eq!(
        library.local("取り戻せなかった")[0].inflection,
        local.inflection
    );
    assert!(
        library
            .local("取り戻す")
            .iter()
            .all(|word| word.inflection.is_none())
    );
    assert!(library.add(0, local));
    assert!(library.lists[0].words[0].inflection.is_none());
}
