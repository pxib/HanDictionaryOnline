use super::*;
use egui::{Event, Modifiers, PointerButton, RawInput};
use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};

fn test_app(ctx: &Context, path: PathBuf) -> App {
    let mut app = App::new(ctx, path);
    app.feature_day = Some(
        SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap()
            .as_secs()
            / 86_400,
    );
    let (word, ja, en) = data::featured().remove(0);
    app.featured_words = vec![(word, Some([ja.into(), en.into(), String::new()]))];
    app
}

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
fn incremental_paint_matches_full_frames() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    let mut painter = crate::paint::Painter::default();
    let mut reference = EguiSoftwareRender::new(ColorFieldOrder::Bgra).with_caching(false);
    for scale in [1., 1.25, 1.5] {
        let width = (1180. * scale) as usize;
        let height = (780. * scale) as usize;
        let mut expected = vec![0u32; width * height];
        let mut actual = expected.clone();
        for i in 0..18 {
            if i == 11 {
                app.open(Dialog::About);
            }
            if i == 15 {
                app.dialog = None;
                app.searched = "test".into();
            }
            let pos = match i {
                2..=4 => pos2(490., 35.),
                5..=7 => pos2(580., 195.),
                8..=10 => pos2(950., 430.),
                _ => pos2(2., 2.),
            };
            let mut input = RawInput {
                screen_rect: Some(rect(Pos2::ZERO, 1180., 780.)),
                events: vec![Event::PointerMoved(pos)],
                ..Default::default()
            };
            input
                .viewports
                .get_mut(&egui::ViewportId::ROOT)
                .unwrap()
                .native_pixels_per_point = Some(scale);
            let mut out = ctx.run_ui(input, |ui| app.ui(ui));
            let meshes = ctx.tessellate(out.shapes, out.pixels_per_point);
            reference.render(
                &mut BufferMutRef::new(bytemuck::cast_slice_mut(&mut expected), width, height),
                &meshes,
                &out.textures_delta,
                scale,
            );
            if i == 10 {
                actual.fill(0xdeadbeef);
            }
            painter.paint(
                &mut BufferMutRef::new(bytemuck::cast_slice_mut(&mut actual), width, height),
                i != 0 && i != 10,
                meshes,
                &out.textures_delta,
                scale,
                app.banner_id(),
            );
            out.textures_delta.clear();
            if let Some(n) = actual
                .iter()
                .zip(&expected)
                .position(|(a, b)| *a != b & 0xffffff)
            {
                panic!(
                    "scale {scale}, frame {i}, ({}, {}) got {:x}, expected {:x}",
                    n % width,
                    n / width,
                    actual[n],
                    expected[n]
                );
            }
        }
        app.clear();
    }
}

#[test]
fn dialogs_scale_and_fade_over_half_a_second() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    let escape = || Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    let mut time = 0.;
    let mut draw = |app: &mut App, events| {
        time += 0.05;
        let mut output = ctx.run_ui(
            RawInput {
                time: Some(time),
                screen_rect: Some(rect(Pos2::ZERO, 1180., 780.)),
                events,
                ..Default::default()
            },
            |ui| app.ui(ui),
        );
        output.textures_delta.clear();
        output
    };
    app.open(Dialog::About);
    draw(&mut app, vec![]);
    let layer = app.dialog_layer.unwrap();
    assert!((ctx.layer_transform_to_global(layer).unwrap().scaling - 1.3).abs() < 0.001);
    for _ in 0..5 {
        draw(&mut app, vec![]);
    }
    assert!((ctx.layer_transform_to_global(layer).unwrap().scaling - 1.0375).abs() < 0.001);
    for _ in 0..6 {
        draw(&mut app, vec![]);
    }
    assert!(ctx.layer_transform_to_global(layer).is_none());
    let closed = draw(&mut app, vec![escape()]);
    let full_width = visible_text(&closed, "About Kotoba").unwrap().width();
    assert!(app.dialog.is_none());
    let faded = draw(&mut app, vec![]);
    assert!(visible_text(&faded, "About Kotoba").is_some());
    assert!(app.dialog_fade.is_some());
    assert!(ctx.memory(|memory| memory.top_modal_layer().is_none()));
    for _ in 0..3 {
        draw(&mut app, vec![]);
    }
    let halfway = draw(&mut app, vec![]);
    let faded_width = visible_text(&halfway, "About Kotoba").unwrap().width();
    assert!((faded_width / full_width - 0.86875).abs() < 0.01);
    assert!(halfway.shapes.iter().any(|shape| {
        matches!(&shape.shape, egui::Shape::Rect(r)
            if r.fill == Color32::from_black_alpha(13)
                && (r.rect.width() - 1180.).abs() < 0.1
                && (r.rect.height() - 780.).abs() < 0.1)
    }));
    for _ in 0..6 {
        draw(&mut app, vec![]);
    }
    assert!(app.dialog_fade.is_none());
    assert!(visible_text(&draw(&mut app, vec![]), "About Kotoba").is_none());

    app.library.animations = false;
    app.open(Dialog::About);
    draw(&mut app, vec![]);
    draw(&mut app, vec![]);
    draw(&mut app, vec![escape()]);
    assert!(app.dialog.is_none());
    assert!(app.dialog_fade.is_none());
    assert!(visible_text(&draw(&mut app, vec![]), "About Kotoba").is_none());

    app.library.animations = true;
    app.open(Dialog::About);
    draw(&mut app, vec![]);
    draw(&mut app, vec![]);
    let pos = pos2(5., 5.);
    for pressed in [true, false] {
        draw(
            &mut app,
            vec![
                Event::PointerMoved(pos),
                Event::PointerButton {
                    pos,
                    button: PointerButton::Primary,
                    pressed,
                    modifiers: Modifiers::NONE,
                },
            ],
        );
    }
    assert!(app.dialog.is_none());
}

fn draw_stroke(ctx: &Context, app: &mut App, points: &[(f32, f32)]) {
    frame(ctx, app, 1180, 780, stroke_events(ctx, points));
}

fn stroke_events(ctx: &Context, points: &[(f32, f32)]) -> Vec<Event> {
    let r = ctx.read_response(Id::unique("ink canvas")).unwrap().rect;
    let at = |(x, y)| r.min + vec2(x, y) * r.width();
    let press = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    let start = at(points[0]);
    let mut events = vec![Event::PointerMoved(start), press(start, true)];
    events.extend(points.iter().map(|p| Event::PointerMoved(at(*p))));
    events.push(press(at(*points.last().unwrap()), false));
    events
}

fn label_position(ctx: &Context, app: &mut App, label: &str) -> Pos2 {
    let mut output = render_frame(ctx, app, 1180, 780, vec![]);
    output.textures_delta.clear();
    visible_text(&output, label).unwrap().center()
}

fn wait_for_candidate(ctx: &Context, app: &mut App, ch: char) -> Pos2 {
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        frame(ctx, app, 1180, 780, vec![]);
        if let Some(tile) = ctx.read_response(Id::unique(("ink match", ch))) {
            return tile.rect.center();
        }
        assert!(Instant::now() < until, "missing candidate {ch}");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn stabilizer_updates_existing_ink_and_persists_without_learning() {
    use crate::handwriting::Stabilizer;
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.library.handwriting.disabled = true;
    app.library.animations = false;
    assert_eq!(app.library.handwriting.stabilizer, Stabilizer::Light);
    app.open(Dialog::Handwriting(Box::new(handwriting::Pad::new(
        &ctx,
        String::new(),
    ))));
    for _ in 0..3 {
        frame(&ctx, &mut app, 1180, 780, vec![]);
    }
    let path: Vec<_> = (0..=80)
        .map(|i| (0.1 + i as f32 / 100., 0.5 + 0.008 * (i as f32 * 0.9).sin()))
        .collect();
    draw_stroke(&ctx, &mut app, &path);
    for (label, value) in [("Strong", Stabilizer::Strong), ("Off", Stabilizer::Off)] {
        let pos = label_position(&ctx, &mut app, label);
        click(&ctx, &mut app, pos.x, pos.y);
        wait_for_candidate(&ctx, &mut app, '一');
        let saved = Library::load(&app.path).unwrap().handwriting;
        assert_eq!(saved.stabilizer, value);
        assert!(saved.disabled);
        assert_eq!(saved.len(), 0);
    }
}

#[test]
fn charts_compose_offline_and_cancel_without_replacing_the_query() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.library.animations = false;
    app.query = "東".into();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Kana chart");
    click_text(&ctx, &mut app, "きょ");
    click_text(&ctx, &mut app, "う");
    click_text(&ctx, &mut app, "Katakana");
    click_text(&ctx, &mut app, "ガ");
    click_text(&ctx, &mut app, "ッ");
    click_text(&ctx, &mut app, "Rare kana");
    click_text(&ctx, &mut app, "ヷ");
    click_text(&ctx, &mut app, "ㇰ");
    click_text(&ctx, &mut app, "Hiragana");
    let out = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&out, "U+1B11F").is_none());
    let has_small_kana = ctx.fonts_mut(|fonts| {
        ["𛄲", "𛅐", "𛅑", "𛅒"]
            .iter()
            .any(|glyph| fonts.has_glyphs(&jp(25.), glyph))
    });
    assert_eq!(visible_text(&out, "Additional small kana").is_some(), has_small_kana);
    click_text(&ctx, &mut app, "ゐ");
    assert_eq!(app.query, "東");
    click_text(&ctx, &mut app, "Use text");
    assert_eq!(app.query, "東きょうガッヷㇰゐ");
    assert!(app.dialog.is_none());
    assert!(app.pending.is_none());

    app.library.show_romaji = false;
    app.searched = "東".into();
    click_text(&ctx, &mut app, "Kana chart");
    let mut out = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&out, "kyo").is_none());
    out.textures_delta.clear();
    click_text(&ctx, &mut app, "ん");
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
    assert_eq!(app.query, "東きょうガッヷㇰゐ");
    assert_eq!(app.searched, "東");
}

#[test]
fn radical_browser_filters_and_inserts_without_a_search() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.library.animations = false;
    app.query = "大".into();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Radicals");
    click_text(&ctx, &mut app, "人亻");
    label_position(&ctx, &mut app, "9 · person");
    let filter = ctx
        .read_response(Id::unique("radical filter"))
        .unwrap()
        .rect
        .center();
    click(&ctx, &mut app, filter.x, filter.y);
    frame(&ctx, &mut app, 1180, 780, vec![Event::Text("Water".into())]);
    label_position(&ctx, &mut app, "85 · water");
    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }],
    );
    assert!(app.pending.is_none());
    click_text(&ctx, &mut app, "水");
    click_text(&ctx, &mut app, "Use text");
    assert_eq!(app.query, "大水");
    assert!(app.searched.is_empty());
    assert!(app.pending.is_none());
}

#[test]
fn ocr_paste_preview_and_cancel() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.library.animations = false;
    app.query = "元".into();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "OCR");
    assert!(matches!(app.dialog, Some(Dialog::Scan(_))));
    #[cfg(windows)]
    {
        click_text(&ctx, &mut app, "Select area");
        assert!(app.take_capture_request());
        assert!(!app.take_capture_request());
    }
    quiz_key(&ctx, &mut app, Key::Escape);
    assert!(app.dialog.is_none());
    assert_eq!(app.query, "元");

    let gray = image::load_from_memory(include_bytes!("../../assets/ocr-vertical.png"))
        .unwrap().to_luma8();
    let image = egui::ColorImage::from_gray(
        [gray.width() as usize, gray.height() as usize], gray.as_raw());
    frame(&ctx, &mut app, 760, 540, vec![Event::PasteImage(image.into())]);
    let until = Instant::now() + Duration::from_secs(10);
    loop {
        let mut out = render_frame(&ctx, &mut app, 760, 540, vec![]);
        out.textures_delta.clear();
        if visible_text(&out, "東京駅新幹線").is_some() {
            assert!(visible_text(&out, "Use text").unwrap().bottom() < 540.);
            assert!(visible_text(&out, "Smart").is_some());
            break;
        }
        assert!(Instant::now() < until, "OCR did not produce the expected draft");
        std::thread::sleep(Duration::from_millis(10));
    }
    assert_eq!(app.query, "元");
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Preserve");
    label_position(&ctx, &mut app, "東京駅\n新幹線");
    click_text(&ctx, &mut app, "Remove");
    label_position(&ctx, &mut app, "東京駅新幹線");
    click_text(&ctx, &mut app, "Preserve");
    click_text(&ctx, &mut app, "Use text");
    assert_eq!(app.query, "東京駅\n新幹線");
    assert!(app.dialog.is_none() && app.searched.is_empty() && app.pending.is_none());
}

#[test]
fn handwriting_composes_query_without_submitting() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.query = "第".into();
    app.library.animations = false;
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let pen = label_position(&ctx, &mut app, "Handwriting");
    click(&ctx, &mut app, pen.x, pen.y);
    assert!(matches!(app.dialog, Some(Dialog::Handwriting(_))));
    draw_stroke(&ctx, &mut app, &[(0.1, 0.45), (0.9, 0.43)]);
    let clear = label_position(&ctx, &mut app, "Clear pad");
    click(&ctx, &mut app, clear.x, clear.y);
    label_position(&ctx, &mut app, "Matches will appear here");
    draw_stroke(&ctx, &mut app, &[(0.1, 0.45), (0.9, 0.43)]);
    draw_stroke(&ctx, &mut app, &[(0.52, 0.1), (0.48, 0.9)]);
    wait_for_candidate(&ctx, &mut app, '十');
    let undo = label_position(&ctx, &mut app, "Undo");
    click(&ctx, &mut app, undo.x, undo.y);
    let first = wait_for_candidate(&ctx, &mut app, '一');
    click(&ctx, &mut app, first.x, first.y);
    label_position(&ctx, &mut app, "Matches will appear here");
    draw_stroke(
        &ctx,
        &mut app,
        &[
            (0.2, 0.15),
            (0.2, 0.88),
            (0.24, 0.17),
            (0.78, 0.14),
            (0.75, 0.86),
            (0.22, 0.88),
        ],
    );
    draw_stroke(&ctx, &mut app, &[(0.21, 0.52), (0.73, 0.49)]);
    let day = wait_for_candidate(&ctx, &mut app, '日');
    click(&ctx, &mut app, day.x, day.y);
    assert_eq!(app.query, "第");
    let insert = label_position(&ctx, &mut app, "Use text");
    click(&ctx, &mut app, insert.x, insert.y);
    assert!(app.dialog.is_none());
    assert_eq!(app.query, "第一日");
    assert!(app.pending.is_none());
    assert!(app.searched.is_empty());
    assert_eq!(Library::load(&app.path).unwrap().handwriting.len(), 2);
    assert_eq!(
        Library::load(&tmp.path().join("other.json"))
            .unwrap()
            .handwriting
            .len(),
        0
    );
    app.open(Dialog::ResetHandwriting);
    for _ in 0..3 {
        frame(&ctx, &mut app, 1180, 780, vec![]);
    }
    let forget = label_position(&ctx, &mut app, "Forget saved shapes");
    click(&ctx, &mut app, forget.x, forget.y);
    assert_eq!(Library::load(&app.path).unwrap().handwriting.len(), 0);
}

#[test]
fn conjugations_open_search_and_close() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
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
    assert!(visible_text(&output, "tabemasu").is_some());
    output.textures_delta.clear();
    // Let the dialog finish scaling before testing its unscaled resize coordinates.
    for _ in 0..30 {
        frame(&ctx, &mut app, 1180, 780, vec![]);
    }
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

// Parallel debug tests share the dictionary and sentence analysis workers.
const ANALYSIS_TIMEOUT: Duration = Duration::from_secs(60);

pub(super) const PASSAGES: [&str; 3] = [
    "今日、今日の日本を支える技術について学んだ。工場では機械を動かすために油を注ぎ、休憩中には茶を注いだ。彼は空いた席に座り、空いた腹を満たした後、空を見上げた。",
    "四月一日、七時四分に起きた彼は、一日中働いた。翌日の二日には二人で二本の酒を買い、八本の箸と六匹の魚を用意した。二十歳の弟は二十日まで滞在する予定だ。",
    "傷が治った後、彼は国を治める方法を学んだ。生まれて初めて生の魚を食べ、生きた魚を観察した。人気のない神社で神主に会い、神々に供える供物を供えた。",
];

#[test]
fn multiline_word_breakdown_without_punctuation() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    let verse = "君と歩いた帰り道\n空いた心を埋めるように\n明日へ続く扉を開いて\n辛い記憶さえ光に変えて";
    frame(&ctx, &mut app, 1180, 780, vec![]);
    ctx.memory_mut(|m| m.request_focus(Id::unique("query")));
    frame(&ctx, &mut app, 1180, 780, vec![Event::Paste(verse.into())]);
    assert_eq!(app.query, verse);
    // A partial word result should not hide the breakdown in Words mode.
    app.searched = app.query.clone();
    app.results = crate::reference::local_matches("光");
    assert!(!app.results.is_empty());
    label_position(&ctx, &mut app, "Sentence breakdown");
    wait_for_analysis(&ctx, &mut app);
    for line in verse.lines() {
        label_position(&ctx, &mut app, line);
    }
}

#[test]
fn reading_picker_replaces_the_selected_occurrence() {
    if !crate::reference::available() {
        return;
    }
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.lookup.mode = search::Mode::Sentences;
    app.query = "研究も行った。".into();
    app.search(&ctx);
    wait_for_analysis(&ctx, &mut app);
    click_text(&ctx, &mut app, "おこなった");
    assert!(app.lookup.reading_menu.is_some());
    click_text(&ctx, &mut app, "いった");
    label_position(&ctx, &mut app, "行った → 行く");
    assert!(app.lookup.reading_menu.is_none());
}

#[test]
fn morphology_and_grouped_vocabulary_share_the_breakdown() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.lookup.mode = search::Mode::Sentences;
    app.query = "猫が魚を食べました。".into();
    app.search(&ctx);
    wait_for_analysis(&ctx, &mut app);
    if crate::reference::available() {
        click_text(&ctx, &mut app, "Morphology");
    }
    for label in [
        "Surface",
        "Lemma",
        "Part of speech",
        "食べ",
        "食べる",
        "Verb",
        "まし",
        "ます",
        "Auxiliary",
    ] {
        label_position(&ctx, &mut app, label);
    }
    if crate::reference::available() {
        click_text(&ctx, &mut app, "Vocabulary");
        label_position(&ctx, &mut app, "食べました → 食べる");
    }
}

#[test]
fn paste_and_analyze_multiple_paragraphs() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.lookup.mode = search::Mode::Sentences;
    frame(&ctx, &mut app, 1180, 780, vec![]);
    ctx.memory_mut(|m| m.request_focus(Id::unique("query")));
    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![Event::Paste(PASSAGES.join("\n\n"))],
    );
    assert_eq!(app.query, PASSAGES.join("\n\n"));
    app.search(&ctx);
    wait_for_analysis(&ctx, &mut app);
    let (range, word, reading) = app.sentence_links.vocabulary(&app.searched).last().unwrap();
    assert_eq!(range.end, app.searched.chars().count() - 1);
    assert_eq!(word.term, "供える");
    assert_eq!(reading, "そなえた");
    label_position(&ctx, &mut app, "Sentence breakdown");
}

fn wait_for_analysis(ctx: &Context, app: &mut App) {
    let deadline = Instant::now() + ANALYSIS_TIMEOUT;
    loop {
        if app.sentence_links.prepare(ctx, &app.searched) && app.lookup.poll() {
            return;
        }
        assert!(Instant::now() < deadline, "sentence search timed out");
        std::thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn pin_from_english_sentence_search_reopens_offline() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.query = "White clouds float in the blue sky #sentences".into();
    app.search(&ctx);
    let sentence = "青空に白い雲が浮かんでいる。";
    let deadline = Instant::now() + ANALYSIS_TIMEOUT;
    while !app.lookup.poll() || !app.sentence_links.prepare(&ctx, sentence) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    let y = label_position(&ctx, &mut app, sentence).y;
    click(&ctx, &mut app, 1040., y);
    let saved = Library::load(&app.path).unwrap();
    assert_eq!(saved.sentences[0].example.ja, sentence);
    assert_eq!(saved.sentences[0].word.term, sentence);
    assert!(!saved.sentences[0].example.focus(&saved.sentences[0].word));
}

#[test]
fn search_tabs_preserve_drafts_and_open_local_results() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.library.animations = false;
    app.query = "日本語".into();
    click_text(&ctx, &mut app, "Kanji");
    assert_eq!(app.query, "日本語");
    assert!(app.searched.is_empty());
    click_text(&ctx, &mut app, "Search");
    assert!(app.pending.is_none());
    label_position(&ctx, &mut app, "On’yomi");
    click_text(&ctx, &mut app, "Sentences with 日");
    assert_eq!(app.lookup.mode, search::Mode::Sentences);
    assert_eq!(app.searched, "日");
    assert!(app.pending.is_none());
    app.query = "猫が魚を食べました。".into();
    app.search(&ctx);
    wait_for_analysis(&ctx, &mut app);
    click_text(&ctx, &mut app, "食べました → 食べる");
    assert_eq!(app.trail.len(), 1);
    click_text(&ctx, &mut app, "Back to results");
    label_position(&ctx, &mut app, "Sentence breakdown");
    click_text(&ctx, &mut app, "Kanji");
    assert_eq!(app.lookup.mode, search::Mode::Kanji);
    label_position(&ctx, &mut app, "Words with 猫");
    assert!(app.pending.is_none());
    assert!(app.library.recent.is_empty());
}

#[test]
fn stroke_preview_returns_to_the_kana_draft() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.library.animations = false;
    set_animations(&ctx, false);
    click_text(&ctx, &mut app, "Kana chart");
    click_text(&ctx, &mut app, "う");
    click_text(&ctx, &mut app, "Stroke order · う");
    label_position(&ctx, &mut app, "Stroke 1 of 2");
    frame(&ctx, &mut app, 1180, 780, vec![Event::Key {
        key: Key::Escape,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }]);
    assert!(matches!(app.dialog, Some(Dialog::Charts(_))));
    // egui measures the returning modal before it becomes interactive.
    frame(&ctx, &mut app, 1180, 780, vec![]);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Use text");
    assert_eq!(app.query, "う");
}

#[test]
fn stroke_preview_switches_forms() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.library.animations = false;
    set_animations(&ctx, false);
    app.open_strokes('主');
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Default");
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "VtLst");
    click_text(&ctx, &mut app, "VtLst");
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Default");
    label_position(&ctx, &mut app, "Stroke 1 of 5");
}

#[test]
fn stroke_practice_guides_drawing() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.library.animations = false;
    set_animations(&ctx, false);
    app.open_strokes('一');
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Practice");
    label_position(&ctx, &mut app, "Start at the red ring.");
    let pad = ctx
        .read_response(Id::unique("stroke practice"))
        .unwrap()
        .rect;
    let left = pad.left_center() + vec2(45., 0.);
    let right = pad.right_center() - vec2(45., 0.);
    for (start, end) in [(right, left), (left, right)] {
        for (pos, pressed) in [(start, true), (end, false)] {
            frame(
                &ctx,
                &mut app,
                1180,
                780,
                vec![
                    Event::PointerMoved(pos),
                    Event::PointerButton {
                        pos,
                        button: PointerButton::Primary,
                        pressed,
                        modifiers: Modifiers::NONE,
                    },
                ],
            );
        }
        label_position(
            &ctx,
            &mut app,
            if start == right {
                "Try again from the red ring."
            } else {
                "Well done!"
            },
        );
    }
    click_text(&ctx, &mut app, "Practice again");
    label_position(&ctx, &mut app, "Start at the red ring.");
    click_text(&ctx, &mut app, "Back to playback");
    label_position(&ctx, &mut app, "Play");
}

#[test]
fn stroke_preview_controls_and_navigation() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.library.animations = false;
    set_animations(&ctx, false);
    app.query = "永 #kanji".into();
    app.search(&ctx);
    click_text(&ctx, &mut app, "Stroke order");
    label_position(&ctx, &mut app, "Stroke 1 of 5");
    click_text(&ctx, &mut app, "Play");
    click_text(&ctx, &mut app, "Pause");
    click_text(&ctx, &mut app, "2×");
    click_text(&ctx, &mut app, "Options");
    click_text(&ctx, &mut app, "Stroke numbers");
    click_text(&ctx, &mut app, "Different colors");
    click_text(&ctx, &mut app, "Guide");
    click_text(&ctx, &mut app, "Options");
    click_text(&ctx, &mut app, "Loop");
    let timeline = ctx.read_response(Id::unique("stroke timeline")).unwrap().rect;
    click(&ctx, &mut app, timeline.center().x, timeline.center().y);
    label_position(&ctx, &mut app, "Stroke 3 of 5");
    let key = |key| Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    };
    frame(&ctx, &mut app, 1180, 780, vec![key(Key::ArrowLeft)]);
    label_position(&ctx, &mut app, "Stroke 2 of 5");
    click_text(&ctx, &mut app, "Restart");
    label_position(&ctx, &mut app, "Stroke 1 of 5");
    frame(&ctx, &mut app, 1180, 780, vec![key(Key::Escape)]);
    assert!(app.dialog.is_none());
    assert_eq!(app.searched, "永");
    app.show_word(crate::reference::local_matches("猫").remove(0));
    label_position(&ctx, &mut app, "Kana strokes");
    click_text(&ctx, &mut app, "ね");
    label_position(&ctx, &mut app, "Stroke order  ·  ね");
    frame(&ctx, &mut app, 1180, 780, vec![key(Key::Escape)]);
    click_text(&ctx, &mut app, "Stroke order");
    label_position(&ctx, &mut app, "Stroke order  ·  猫");
}

#[test]
fn render() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.library.animations = false;
    set_animations(&ctx, false);
    let mut renderer = EguiSoftwareRender::new(ColorFieldOrder::Rgba).with_caching(false);
    for (name, width, height) in [
        ("home", 1180, 780),
        ("small", 760, 600),
        ("ocr", 760, 540),
        ("kana", 1180, 780),
        ("kana_small", 760, 540),
        ("radicals", 1180, 780),
        ("radicals_small", 760, 540),
        ("handwriting", 760, 540),
        ("lists", 1180, 780),
        ("dashboard", 1180, 780),
        ("dashboard_progress", 1180, 780),
        ("dashboard_small", 760, 780),
        ("dashboard_sentences", 1180, 780),
        ("reconstruction", 760, 650),
        ("context_reading", 1180, 780),
        ("automatic", 760, 620),
        ("sentence_answer", 760, 760),
        ("listening", 1180, 780),
        ("kanji", 760, 740),
        ("quiz", 1180, 780),
        ("quiz_answer", 760, 540),
        ("quiz_results", 1180, 780),
        ("quiz_lists", 1180, 780),
        ("quiz_lists_small", 760, 540),
        ("writing", 760, 540),
        ("writing_answer", 760, 540),
        ("writing_large", 1180, 780),
        ("save", 1180, 780),
        ("kanji_search", 760, 650),
        ("stroke_order", 760, 540),
        ("sentence_search", 1180, 780),
        ("morphology", 760, 740),
        ("reading_options", 760, 740),
        ("sentence_examples", 760, 650),
        ("results", 1180, 780),
        ("long_query", 1180, 780),
        ("long_query_small", 760, 540),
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
            "ocr" => app.open(Dialog::Scan(Box::default())),
            "kana" | "kana_small" | "radicals" | "radicals_small" => {
                let tab = if name.starts_with("kana") {
                    charts::Tab::Kana
                } else {
                    charts::Tab::Radicals
                };
                app.open(Dialog::Charts(charts::Charts::new(
                    &ctx,
                    tab,
                    String::new(),
                )));
            }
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
            "handwriting" => {
                app.open(Dialog::Handwriting(Box::new(handwriting::Pad::preview(
                    &ctx,
                ))));
            }
            "lists" => {
                app.dialog = None;
                app.go(Page::List(1));
            }
            "dashboard" | "dashboard_small" => app.go(Page::Dashboard),
            "dashboard_sentences" => {
                app.sentence_tab = true;
                app.go(Page::Dashboard);
            }
            "context_reading" | "reconstruction" | "sentence_answer" | "automatic" => {
                app.library.automatic_check = name == "automatic";
                app.skill = if name == "reconstruction" {
                    Skill::Reconstruction
                } else {
                    Skill::ContextReading
                };
                app.start(0);
                if name == "automatic" {
                    app.quiz.as_mut().unwrap().questions[0]
                        .exercise
                        .as_mut()
                        .unwrap()
                        .input = "よる".into();
                }
                if name == "sentence_answer" {
                    app.quiz.as_mut().unwrap().questions[0]
                        .exercise
                        .as_mut()
                        .unwrap()
                        .revealed = true;
                }
            }
            "dashboard_progress" => {
                let now = chrono::Local::now();
                let targets = Target::collect(app.library.lists.iter().flat_map(|l| &l.words));
                for (i, target) in targets.iter().take(71).enumerate() {
                    let days = [0, 3, 5, 0, 2, 3, 6, 1, 2, 0, 4][i % 11];
                    app.library
                        .learning
                        .answer(
                            target.skill,
                            &target.id,
                            i % 13 != 0,
                            now - chrono::Days::new(days),
                        )
                        .unwrap();
                }
                app.go(Page::Dashboard);
            }
            "quiz_answer" => {
                let q = &mut app.quiz.as_mut().unwrap().questions[0];
                q.pick = Some(q.answer);
                q.feedback = "Next review tomorrow".into();
            }
            "quiz_results" => {
                let quiz = app.quiz.as_mut().unwrap();
                quiz.index = quiz.questions.len();
                for (i, q) in quiz.questions.iter_mut().enumerate() {
                    q.pick = Some(if i < 2 { (q.answer + 1) % 4 } else { q.answer });
                }
            }
            "quiz_lists" | "quiz_lists_small" => {
                app.quiz = None;
                app.skill = Skill::Handwriting;
            }
            "writing" => app.start(1),
            "writing_large" => {
                app.start(0);
                let questions = &mut app.quiz.as_mut().unwrap().questions;
                let book = questions.iter().position(|q| q.id == "本").unwrap();
                questions.swap(0, book);
            }
            "writing_answer" => {
                let quiz = app.quiz.as_mut().unwrap();
                quiz.questions[0].pick = Some(0);
                quiz.questions[0].feedback = "Next review in 10 minutes".into();
                quiz.correction =
                    Some(crate::learning::Correction::new(None, chrono::Local::now()));
            }
            "listening" | "kanji" | "quiz" => {
                app.skill = match name {
                    "listening" => Skill::Listening,
                    "kanji" => Skill::KanjiReading,
                    _ => Skill::Meaning,
                };
                app.start(1);
            }
            "save" => {
                app.go(Page::Dictionary);
                app.open(Dialog::Save(data::featured()[0].0.clone()));
            }
            "stroke_order" => app.open(Dialog::Strokes(strokes::Preview::sample())),
            "morphology" => app.lookup.morphology = true,
            "reading_options" => {
                app.query = "来月の一日は仕事がある。 #sentences".into();
                app.search(&ctx);
                wait_for_analysis(&ctx, &mut app);
                app.lookup.reading_menu = app
                    .sentence_links
                    .vocabulary(&app.searched)
                    .position(|(_, _, reading)| reading == "ついたち");
            }
            "kanji_search" | "sentence_search" | "sentence_examples" => {
                app.dialog = None;
                app.go(Page::Dictionary);
                app.query = match name {
                    "kanji_search" => "日本語 #kanji",
                    "sentence_search" => "猫が魚を食べました。 #sentences",
                    _ => "猫 #sentences",
                }
                .into();
                app.search(&ctx);
                if name != "kanji_search" {
                    wait_for_analysis(&ctx, &mut app);
                }
            }
            "results" => {
                app.lookup = Default::default();
                app.dialog = None;
                app.searched = "猫".into();
                app.query = "猫".into();
                app.source = "Local results".into();
                app.results = app.library.local("猫");
            }
            "long_query" | "long_query_small" => {
                app.query = "窓を開けると涼しい風が入ってきたので、読みかけの本を手に取った。".into();
                app.searched = app.query.clone();
                app.results.clear();
                wait_for_analysis(&ctx, &mut app);
            }
            "deconjugation" | "deconjugation_small" => {
                app.searched = "取り戻せなかった".into();
                app.query = app.searched.clone();
                app.results = crate::reference::deinflected_matches(&app.searched);
            }
            _ => {}
        }
        let mut pixels = vec![[0u8; 4]; width * height];
        for frame_index in 0..if name == "save" { 15 } else { 3 } {
            let mut events = Vec::new();
            if name == "writing_large" && frame_index == 1 {
                for path in strokes::stroke_order('本').unwrap()() {
                    let points: Vec<_> = path.iter().map(|p| (p.x / 109., p.y / 109.)).collect();
                    events.extend(stroke_events(&ctx, &points));
                }
            }
            let mut out = render_frame(&ctx, &mut app, width, height, events);
            if frame_index == 2 {
                if name.starts_with("long_query") {
                    let tabs = visible_text(&out, "Sentences").unwrap();
                    let back = visible_text(&out, "Back").unwrap();
                    let breakdown = visible_text(&out, "Sentence breakdown").unwrap();
                    assert!(tabs.bottom() < back.top() && back.bottom() < breakdown.top());
                }
                let label = match name {
                    "morphology" => Some("Auxiliary"),
                    "writing_large" => Some("5 / 5 strokes"),
                    "writing_answer" | "quiz_answer" => Some("Space or Enter"),
                    "quiz_lists_small" => Some("Handwriting"),
                    "writing" => Some("Check answer"),
                    _ => None,
                };
                if let Some(label) = label {
                    assert!(visible_text(&out, label).unwrap().bottom() < height as f32);
                }
            }
            let shapes = ctx.tessellate(out.shapes, out.pixels_per_point);
            renderer.render(
                &mut BufferMutRef::new(&mut pixels, width, height),
                &shapes,
                &out.textures_delta,
                out.pixels_per_point,
            );
            out.textures_delta.clear();
        }
        if name == "handwriting" {
            let pad = ctx.read_response(Id::unique("ink canvas")).unwrap().rect;
            assert!(pad.left() > 0. && pad.bottom() < height as f32 - 100.);
        } else if name.starts_with("conjugations") {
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
fn home_displays_fetched_words_and_handles_missing_examples() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.featured_words.clear();
    let (send, receive) = std::sync::mpsc::channel();
    app.pending_featured = Some(receive);
    label_position(&ctx, &mut app, "Loading words from Jisho…");

    let daily = Word::new("鳥", "とり", "bird", "Noun");
    let another = Word::new("走る", "はしる", "to run", "Godan verb with ru ending");
    send.send(vec![(daily, None), (another, None)]).unwrap();
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    output.textures_delta.clear();
    assert!(visible_text(&output, "Word of the day").is_some());
    assert!(visible_text(&output, "bird").is_some());
    assert!(visible_text(&output, "Example sentence").is_none());
    click_text(&ctx, &mut app, "Another word");
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    output.textures_delta.clear();
    assert!(visible_text(&output, "Featured word").is_some());
    assert!(visible_text(&output, "to run").is_some());
    click_text(&ctx, &mut app, "Another word");
    label_position(&ctx, &mut app, "bird");

    app.featured_words.clear();
    let (send, receive) = std::sync::mpsc::channel();
    app.pending_featured = Some(receive);
    send.send(Vec::new()).unwrap();
    label_position(&ctx, &mut app, "Featured words are unavailable from Jisho.");
    label_position(&ctx, &mut app, "Retry");
}

#[test]
fn add_from_home() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = tmp.path().join("test.json");
    let mut app = test_app(&ctx, path.clone());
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
    let mut app = test_app(&ctx, path.clone());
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
    app.pending = Some(dictionary::Pending::from_receiver(receiver));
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
    let mut app = test_app(&ctx, path.clone());
    assert!(app.library.show_romaji);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click(&ctx, &mut app, 900., 35.);
    assert_eq!(app.page, Page::Settings);
    click(&ctx, &mut app, 75., 228.);
    assert!(!app.library.show_romaji);
    assert!(!Library::load(&path).unwrap().show_romaji);
    app.go(Page::Dictionary);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let app = test_app(&ctx, path);
    assert!(!app.library.show_romaji);
}

#[test]
fn tts_layers_setting_persists() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = tmp.path().join("library.json");
    let mut app = test_app(&ctx, path.clone());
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
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.library.tts_layers = audio::TtsLayers::JishoOnly;
    app.library.animations = false;
    set_animations(&ctx, false);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let deadline = Instant::now() + ANALYSIS_TIMEOUT;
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
        app.toasts
            .last()
            .is_some_and(|(message, _, _)| message.contains("Sentence playback requires"))
    );
    app.toasts.clear();
    app.show_word(crate::reference::local_matches("食べる").remove(0));
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    output.textures_delta.clear();
    let sentence = visible_text(&output, "もっと果物を食べるべきです。").unwrap();
    click(&ctx, &mut app, sentence.right() + 19., sentence.center().y);
    assert!(
        app.toasts
            .last()
            .is_some_and(|(message, _, _)| message.contains("Sentence playback requires"))
    );
    assert!(app.pronunciation.is_none());
}

#[test]
fn example_sentence_particle_and_honorific_previews() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.library.animations = false;
    set_animations(&ctx, false);
    ctx.global_style_mut(|style| {
        style.interaction.tooltip_delay = 0.;
        style.interaction.show_tooltips_only_when_still = false;
    });
    app.query = "日本語 #sentences".into();
    app.search(&ctx);
    wait_for_analysis(&ctx, &mut app);
    let sentence = "日本語がお上手ですね。";
    let deadline = Instant::now() + ANALYSIS_TIMEOUT;
    while !app.sentence_links.prepare(&ctx, sentence) {
        assert!(Instant::now() < deadline);
        std::thread::sleep(Duration::from_millis(10));
    }
    frame(&ctx, &mut app, 1180, 780, vec![]);
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    output.textures_delta.clear();
    let line = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            egui::Shape::Text(text) if text.galley.text() == sentence => Some(text),
            _ => None,
        })
        .unwrap();
    let at = |index: usize| {
        let row = &line.galley.rows[0];
        let glyph = &row.glyphs[index];
        pos2(
            line.pos.x + row.pos.x + glyph.pos.x + glyph.advance_width / 2.,
            line.visual_bounding_rect().center().y,
        )
    };
    for (pointer, headword) in [(at(3), "が"), (at(4), "お上手"), (at(6), "お上手")] {
        frame(
            &ctx,
            &mut app,
            1180,
            780,
            vec![Event::PointerMoved(pointer)],
        );
        frame(&ctx, &mut app, 1180, 780, vec![]);
        let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
        output.textures_delta.clear();
        assert!(visible_text(&output, headword).is_some(), "{headword}");
        assert!(visible_text(&output, "顔").is_none());
        let hint = visible_text(&output, "Click to open word page").unwrap();
        assert!(hint.bottom() < visible_text(&output, "じょうず").unwrap().top());
    }
    click(&ctx, &mut app, at(4).x, at(4).y);
    assert_eq!(app.trail.len(), 1);
    label_position(&ctx, &mut app, "skill, proficiency, dexterity");
}

#[test]
fn featured_sentence_word_preview_and_navigation() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    app.library.animations = false;
    set_animations(&ctx, false);
    let mut style = (*ctx.global_style()).clone();
    style.interaction.tooltip_delay = 0.;
    style.interaction.show_tooltips_only_when_still = false;
    ctx.set_global_style(style);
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
    let deadline = Instant::now() + ANALYSIS_TIMEOUT;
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
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click(&ctx, &mut app, 137., 420.);
    assert_eq!(app.trail.len(), 1);
    click_text(&ctx, &mut app, "漏");
    let heading = label_position(&ctx, &mut app, "Words with 漏");
    click(&ctx, &mut app, heading.x, heading.y + 55.);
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
    let mut app = test_app(&ctx, tmp.path().join("library.json"));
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
    let mut app = test_app(&ctx, path.clone());
    app.library.animations = false;
    set_animations(&ctx, false);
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
    let label = app.quiz.as_ref().unwrap().questions[0].choices[answer].clone();
    click_text(&ctx, &mut app, &label);
    assert_eq!(app.quiz.as_ref().unwrap().score(), 1);
    click_text(&ctx, &mut app, "See results");
    let saved = Library::load(&path).unwrap();
    assert_eq!((saved.quizzes, saved.correct, saved.answered), (1, 1, 1));
    assert_eq!(saved.lists[0].words[0].meanings[0], "A dog");
}

#[test]
fn offline_lookup_and_save() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let path = tmp.path().join("test.json");
    let mut app = test_app(&ctx, path.clone());
    app.query = "sakura".into();
    app.searched = app.query.clone();
    app.results = app.library.local(&app.query);
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending = Some(dictionary::Pending::from_receiver(rx));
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
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.searched = "食べました".into();
    let (tx, rx) = std::sync::mpsc::channel();
    app.pending = Some(dictionary::Pending::from_receiver(rx));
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
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    app.searched = "待ってる".into();
    let recovered = crate::reference::deinflected_matches(&app.searched)
        .into_iter()
        .find(|word| word.term == "待つ")
        .unwrap();
    let exact = Word::new("待ってる", "まってる", "Exact headword", "Expression");
    let unrelated = Word::new("別", "べつ", "Unrelated result", "Noun");
    app.results = vec![exact.clone()];
    let (send, receive) = std::sync::mpsc::channel();
    app.pending = Some(dictionary::Pending::from_receiver(receive));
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
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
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
    app.pending = Some(dictionary::Pending::from_receiver(receive));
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

fn click_text(ctx: &Context, app: &mut App, label: &str) {
    let mut out = render_frame(ctx, app, 1180, 780, vec![]);
    let p = visible_text(&out, label)
        .unwrap_or_else(|| panic!("Missing {label}"))
        .center();
    out.textures_delta.clear();
    click(ctx, app, p.x, p.y);
}

#[test]
fn legacy_library_daily_review_and_partial_quiz_persist() {
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.json");
    let mut data = serde_json::to_value(Library::default()).unwrap();
    data.as_object_mut().unwrap().remove("learning");
    data["quizzes"] = 12.into();
    data["correct"] = 51.into();
    data["answered"] = 60.into();
    std::fs::write(&path, serde_json::to_vec(&data).unwrap()).unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, path.clone());
    assert!(!app.read_error);
    assert!(app.library.learning.cards.is_empty());
    let now = chrono::Local::now();
    app.library
        .learning
        .answer(
            Skill::Recognition,
            "猫",
            false,
            now - chrono::Duration::hours(1),
        )
        .unwrap();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Dashboard");
    click_text(&ctx, &mut app, "Review 1");
    let q = &app.quiz.as_ref().unwrap().questions[0];
    assert_eq!(q.skill, Skill::Recognition);
    assert_eq!(q.choices[q.answer], "猫");
    click_text(&ctx, &mut app, "猫");
    let loaded = Library::load(&path).unwrap();
    assert_eq!(serde_json::to_value(&loaded.lists).unwrap(), data["lists"]);
    assert_eq!(
        (loaded.quizzes, loaded.correct, loaded.answered),
        (12, 51, 60)
    );
    let card = loaded.learning.get(Skill::Recognition, "猫").unwrap();
    assert_eq!(card.counts.answered, 2);
    assert!(!card.ready(now));
    click_text(&ctx, &mut app, "Dashboard");
    click_text(&ctx, &mut app, "Resume quiz");
    click_text(&ctx, &mut app, "See results");
    let loaded = Library::load(&path).unwrap();
    assert_eq!(
        (loaded.quizzes, loaded.correct, loaded.answered),
        (13, 52, 61)
    );
    assert_eq!(
        loaded
            .learning
            .get(Skill::Recognition, "猫")
            .unwrap()
            .counts
            .answered,
        2
    );
}

fn quiz_key(ctx: &Context, app: &mut App, key: Key) {
    let events = [true, false].map(|pressed| Event::Key {
        key,
        physical_key: None,
        pressed,
        repeat: false,
        modifiers: Modifiers::NONE,
    });
    frame(ctx, app, 1180, 780, events.into());
}

#[test]
fn handwriting_quiz_recognizes_ink_and_retries_with_a_clean_pad() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = test_app(&ctx, tmp.path().join("test.json"));
    set_animations(&ctx, false);
    app.library.lists.truncate(1);
    app.library.lists[0].words = vec![Word::new("十", "じゅう", "Ten", "")];
    app.go(Page::Quiz);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Handwriting");
    click_text(&ctx, &mut app, "Everyday Japanese");
    let mut out = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&out, "十").is_none());
    assert!(visible_text(&out, "Write the kanji").is_some());
    out.textures_delta.clear();
    click_text(&ctx, &mut app, "Check answer");
    quiz_key(&ctx, &mut app, Key::Space);
    assert!(app.library.learning.history.is_empty());
    let horizontal = &[(0.1, 0.45), (0.9, 0.43)];
    let vertical = &[(0.52, 0.1), (0.48, 0.9)];
    draw_stroke(&ctx, &mut app, horizontal);
    click_text(&ctx, &mut app, "Undo");
    label_position(&ctx, &mut app, "0 / 2 strokes");
    draw_stroke(&ctx, &mut app, horizontal);
    click_text(&ctx, &mut app, "Clear pad");
    label_position(&ctx, &mut app, "0 / 2 strokes");
    let wait = |app: &mut App| {
        let start = Instant::now();
        while app.quiz.as_ref().unwrap().questions[0].pick.is_none() {
            assert!(start.elapsed() < Duration::from_secs(15));
            std::thread::sleep(Duration::from_millis(15));
            frame(&ctx, app, 1180, 780, vec![]);
        }
    };
    draw_stroke(&ctx, &mut app, horizontal);
    click_text(&ctx, &mut app, "Check answer");
    wait(&mut app);
    assert_eq!(app.quiz.as_ref().unwrap().score(), 0);
    label_position(&ctx, &mut app, "Count as correct");
    quiz_key(&ctx, &mut app, Key::Space);
    assert!(app.quiz_pad.is_none());
    click_text(&ctx, &mut app, "Retry missed");
    label_position(&ctx, &mut app, "0 / 2 strokes");
    draw_stroke(&ctx, &mut app, horizontal);
    draw_stroke(&ctx, &mut app, vertical);
    quiz_key(&ctx, &mut app, Key::Enter);
    wait(&mut app);
    assert_eq!(app.quiz.as_ref().unwrap().score(), 1);
    click_text(&ctx, &mut app, "Stroke order");
    assert!(matches!(app.dialog, Some(Dialog::Strokes(_))));
    quiz_key(&ctx, &mut app, Key::Space);
    assert_eq!(app.quiz.as_ref().unwrap().index, 0);
    quiz_key(&ctx, &mut app, Key::Escape);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    quiz_key(&ctx, &mut app, Key::Space);
    let saved = Library::load(&app.path).unwrap();
    assert_eq!((saved.quizzes, saved.correct, saved.answered), (2, 1, 2));
    assert_eq!(saved.handwriting.len(), 0);
    let counts = &saved.learning.get(Skill::Handwriting, "十").unwrap().counts;
    assert_eq!((counts.correct, counts.answered), (1, 2));
}

#[test]
fn space_continues_graded_sentences_without_playback() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = sentence_app(&ctx, tmp.path().join("test.json"));
    click_text(&ctx, &mut app, "Comprehension");
    click_text(&ctx, &mut app, "Think of a translation or type one here");
    quiz_key(&ctx, &mut app, Key::Space);
    assert!(app.pronunciation.is_none());
    assert_eq!(app.quiz.as_ref().unwrap().index, 0);
    click_text(&ctx, &mut app, "Show answer");
    click_text(&ctx, &mut app, "2   Got it");
    quiz_key(&ctx, &mut app, Key::Space);
    assert!(app.pronunciation.is_none());
    assert_eq!(app.library.quizzes, 1);
}

fn listening_quiz(ctx: &Context, path: PathBuf) -> App {
    let mut app = test_app(ctx, path);
    app.library.lists.truncate(1);
    app.library.lists[0].words.truncate(1);
    app.library.tts_layers = audio::TtsLayers::WindowsOnly;
    app.skill = Skill::Listening;
    app.start(0);
    frame(ctx, &mut app, 1180, 780, vec![]);
    app
}

#[test]
fn listening_requires_success_and_skip_does_not_grade() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = listening_quiz(&ctx, tmp.path().join("test.json"));
    let mut output = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&output, "猫").is_none() && visible_text(&output, "ねこ").is_none());
    output.textures_delta.clear();
    click_text(&ctx, &mut app, "Cat");
    assert!(app.quiz.as_ref().unwrap().questions[0].pick.is_none());
    app.quiz.as_mut().unwrap().questions[0].playback = Playback::Failed;
    click_text(&ctx, &mut app, "Cat");
    assert!(app.quiz.as_ref().unwrap().questions[0].pick.is_none());
    click_text(&ctx, &mut app, "Skip");
    assert!(app.library.learning.history.is_empty());
    assert_eq!(app.library.quizzes, 0);
    assert_eq!(app.page, Page::Dashboard);
    click_text(&ctx, &mut app, "Listening");
    assert_eq!(
        app.quiz.as_ref().unwrap().questions[0].skill,
        Skill::Listening
    );
    app.quiz.as_mut().unwrap().questions[0].playback = Playback::Heard;
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Cat");
    assert_eq!(app.quiz.as_ref().unwrap().score(), 1);
    assert_eq!(app.library.learning.cards[&Skill::Listening].len(), 1);
    quiz_key(&ctx, &mut app, Key::Space);
    assert!(app.pronunciation.is_none());
    assert_eq!(app.library.quizzes, 1);
}

#[cfg(windows)]
#[test]
#[ignore = "requires an installed Japanese voice and audio device"]
fn live_listening_exercise() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = listening_quiz(&ctx, tmp.path().join("test.json"));
    click_text(&ctx, &mut app, "Play audio");
    let started = Instant::now();
    while app.pronunciation.is_some() && started.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(50));
        frame(&ctx, &mut app, 1180, 780, vec![]);
    }
    assert!(app.quiz.as_ref().unwrap().questions[0].playback == Playback::Heard);
    click_text(&ctx, &mut app, "Cat");
    click_text(&ctx, &mut app, "See results");
    assert_eq!(Library::load(&app.path).unwrap().correct, 1);
}

fn sentence_app(ctx: &Context, path: PathBuf) -> App {
    let mut app = test_app(ctx, path);
    app.library.lists.clear();
    app.library.sentences.push(crate::sentences::Pinned::new(
        &Word::new("猫", "ねこ", "Cat", "Noun"),
        crate::sentences::Example::local("猫が魚を食べました。", "The cat ate fish.", ""),
    ));
    app.library.tts_layers = audio::TtsLayers::WindowsOnly;
    app.go(Page::Dashboard);
    frame(ctx, &mut app, 1180, 780, vec![]);
    click_text(ctx, &mut app, "Sentences");
    app
}

#[test]
fn sentence_recall_requires_grading_and_shares_daily_reviews() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = sentence_app(&ctx, tmp.path().join("test.json"));
    click_text(&ctx, &mut app, "Missing word");
    let mut out = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&out, "【　　　】が魚を食べました。").is_some());
    assert!(visible_text(&out, "猫が魚を食べました。").is_none());
    out.textures_delta.clear();
    click_text(&ctx, &mut app, "Show answer");
    assert!(app.library.learning.history.is_empty());
    click_text(&ctx, &mut app, "1   Again");
    let saved = Library::load(&app.path).unwrap();
    let q = &app.quiz.as_ref().unwrap().questions[0];
    assert!(saved.learning.get(Skill::Context, &q.id).unwrap().weak());
    assert!(
        saved
            .learning
            .get(Skill::Meaning, &crate::sentences::word_id(&q.word))
            .is_none()
    );
    click_text(&ctx, &mut app, "See results");
    click_text(&ctx, &mut app, "Retry missed");
    assert!(
        !app.quiz.as_ref().unwrap().questions[0]
            .exercise
            .as_ref()
            .unwrap()
            .revealed
    );
    click_text(&ctx, &mut app, "Show answer");
    click_text(&ctx, &mut app, "2   Got it");
    click_text(&ctx, &mut app, "See results");
    click_text(&ctx, &mut app, "Dashboard");
    assert_eq!(
        app.library
            .learning
            .history
            .values()
            .map(|h| h.answered)
            .sum::<u64>(),
        2
    );
    let pool = app.examples.pool(&app.library, None);
    let t = pool.iter().find(|t| t.skill == Skill::Dictation).unwrap();
    let id = t.id.clone();
    app.library
        .learning
        .answer(
            Skill::Dictation,
            &id,
            false,
            chrono::Local::now() - chrono::Duration::hours(1),
        )
        .unwrap();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Review 1");
    assert_eq!(
        app.quiz.as_ref().unwrap().questions[0].skill,
        Skill::Dictation
    );
    let mut out = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    for hidden in [
        "猫が魚を食べました。",
        "The cat ate fish.",
        "Show answer",
        "2   Got it",
    ] {
        assert!(visible_text(&out, hidden).is_none());
    }
    out.textures_delta.clear();
    click_text(&ctx, &mut app, "Skip");
    assert_eq!(
        app.library
            .learning
            .get(Skill::Dictation, &id)
            .unwrap()
            .counts
            .answered,
        1
    );
}

#[test]
fn reconstruct_tiles_and_accept_alternate_word_order() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = sentence_app(&ctx, tmp.path().join("test.json"));
    click_text(&ctx, &mut app, "Reconstruction");
    for name in ["猫", "Undo", "魚を", "猫", "が", "食べました。"] {
        click_text(&ctx, &mut app, name);
    }
    let exercise = app.quiz.as_ref().unwrap().questions[0]
        .exercise
        .as_ref()
        .unwrap();
    assert_eq!(exercise.assembled(), "魚を猫が食べました。");
    click_text(&ctx, &mut app, "Show answer");
    click_text(&ctx, &mut app, "2   Got it");
    assert_eq!(app.quiz.as_ref().unwrap().score(), 1);
}

#[cfg(windows)]
#[test]
#[ignore = "requires an installed Japanese speech voice and audio device"]
fn live_sentence_dictation() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = sentence_app(&ctx, tmp.path().join("test.json"));
    click_text(&ctx, &mut app, "Dictation");
    click_text(&ctx, &mut app, "Play audio");
    assert!(
        matches!(app.pronunciation.as_ref().map(|p|&p.utterance),Some(audio::Utterance::Sentence(ja)) if ja=="猫が魚を食べました。")
    );
    let start = Instant::now();
    while app.pronunciation.is_some() && start.elapsed() < Duration::from_secs(20) {
        std::thread::sleep(Duration::from_millis(50));
        frame(&ctx, &mut app, 1180, 780, vec![]);
    }
    click_text(&ctx, &mut app, "Show answer");
    click_text(&ctx, &mut app, "2   Got it");
    assert_eq!(
        Library::load(&app.path).unwrap().learning.cards[&Skill::Dictation].len(),
        1
    );
}

#[test]
#[ignore = "requires Tatoeba network access"]
fn live_tatoeba_offline_practice() {
    let ctx = Context::default();
    let result = crate::tatoeba::fetch(crate::tatoeba::search_url("猫"), ctx)
        .recv_timeout(Duration::from_secs(15))
        .unwrap()
        .unwrap();
    let example = result
        .data
        .iter()
        .find_map(crate::sentences::Example::online)
        .expect("direct English translation");
    let mut library = Library::default();
    let anchor = library.lists[0].words[0].clone();
    library.lists.clear();
    library
        .sentences
        .push(crate::sentences::Pinned::new(&anchor, example));
    let tmp = tempfile::tempdir().unwrap();
    let path = tmp.path().join("library.json");
    library.save(&path).unwrap();
    let loaded = Library::load(&path).unwrap();
    let mut bank = crate::sentences::Catalog::default();
    let pool = bank.pool(&loaded, None);
    assert!(pool.iter().any(|t| t.skill == Skill::Comprehension
        && t.example.unwrap().translations[0][1].contains("Tatoeba #")));
}

#[test]
fn embedded_sentences_are_available_without_network() {
    let mut library = Library::default();
    library.lists[0].words.push(data::featured()[0].0.clone());
    let mut bank = crate::sentences::Catalog::default();
    let pool = bank.pool(&library, None);
    for skill in Skill::SENTENCES {
        assert!(
            pool.iter()
                .any(|t| t.skill == skill && t.example.unwrap().translations[0][1] == "Kotoba"),
            "Missing {skill:?}"
        );
    }
    if !crate::reference::available() {
        let count = pool
            .iter()
            .filter(|t| t.skill == Skill::Comprehension)
            .count();
        assert_eq!(count, 12);
    }
}

#[test]
fn automatic_grading_persists_and_accepting_an_alternative_replaces_the_miss() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = sentence_app(&ctx, tmp.path().join("test.json"));
    click_text(&ctx, &mut app, "Missing word");
    assert!(!app.library.automatic_check);
    click_text(&ctx, &mut app, "Automatic check");
    assert!(Library::load(&app.path).unwrap().automatic_check);
    click_text(&ctx, &mut app, "Check answer");
    assert!(app.library.learning.history.is_empty());
    let q = &mut app.quiz.as_mut().unwrap().questions[0];
    let id = q.id.clone();
    q.exercise.as_mut().unwrap().input = "小猫".into();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Check answer");
    assert_eq!(app.quiz.as_ref().unwrap().questions[0].pick, Some(0));
    assert!(
        app.library
            .learning
            .get(Skill::Context, &id)
            .unwrap()
            .weak()
    );
    click_text(&ctx, &mut app, "Count as correct");
    let saved = Library::load(&app.path).unwrap();
    let card = saved.learning.get(Skill::Context, &id).unwrap();
    assert_eq!((card.counts.answered, card.counts.correct), (1, 1));
    assert!(!card.weak());
    assert!(card.retry_at.is_none());
    let stats = saved.learning.history.values().next().unwrap();
    assert_eq!((stats.answered, stats.correct), (1, 1));
    click_text(&ctx, &mut app, "See results");
    assert_eq!((app.library.answered, app.library.correct), (1, 1));
    click_text(&ctx, &mut app, "Practice again");
    let q = &mut app.quiz.as_mut().unwrap().questions[0];
    q.exercise.as_mut().unwrap().input = " ネコ！".into();
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Check answer");
    assert_eq!(app.quiz.as_ref().unwrap().score(), 1);
    let counts = &app
        .library
        .learning
        .get(Skill::Context, &id)
        .unwrap()
        .counts;
    assert_eq!((counts.answered, counts.correct), (2, 2));
    app.go(Page::Settings);
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Automatic check");
    assert!(!Library::load(&app.path).unwrap().automatic_check);
}

#[test]
fn automatic_translation_accepts_all_references_and_keeps_audio_gate() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = sentence_app(&ctx, tmp.path().join("test.json"));
    app.library.automatic_check = true;
    app.library.sentences[0]
        .example
        .translations
        .push(["A cat ate a fish.".into(), "Test".into()]);
    click_text(&ctx, &mut app, "Sentence listening");
    let q = &mut app.quiz.as_mut().unwrap().questions[0];
    q.exercise.as_mut().unwrap().input = "A CAT ate  a fish!".into();
    let mut out = render_frame(&ctx, &mut app, 1180, 780, vec![]);
    assert!(visible_text(&out, "Check answer").is_none());
    out.textures_delta.clear();
    app.quiz.as_mut().unwrap().questions[0].playback = Playback::Heard;
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Check answer");
    assert_eq!(app.quiz.as_ref().unwrap().score(), 1);
}

#[test]
fn reconstruction_check_requires_all_tiles() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = sentence_app(&ctx, tmp.path().join("test.json"));
    app.library.automatic_check = true;
    click_text(&ctx, &mut app, "Reconstruction");
    click_text(&ctx, &mut app, "猫");
    click_text(&ctx, &mut app, "Check answer");
    assert!(app.library.learning.history.is_empty());
    for tile in ["が", "魚を", "食べました。"] {
        click_text(&ctx, &mut app, tile);
    }
    click_text(&ctx, &mut app, "Check answer");
    assert_eq!(app.quiz.as_ref().unwrap().score(), 1);
}

#[test]
fn automatic_dictation_waits_for_readings_and_enter_grades_once() {
    let tmp = tempfile::tempdir().unwrap();
    let ctx = Context::default();
    let mut app = sentence_app(&ctx, tmp.path().join("test.json"));
    app.library.automatic_check = true;
    click_text(&ctx, &mut app, "Dictation");
    app.quiz.as_mut().unwrap().questions[0].playback = Playback::Heard;
    frame(&ctx, &mut app, 1180, 780, vec![]);
    click_text(&ctx, &mut app, "Type the Japanese sentence");
    let answer = if crate::reference::available() {
        "ネコが魚をたべました"
    } else {
        "猫が魚を食べました"
    };
    frame(&ctx, &mut app, 1180, 780, vec![Event::Text(answer.into())]);
    let start = Instant::now();
    while !app.sentence_links.prepare(&ctx, "猫が魚を食べました。") {
        assert!(start.elapsed() < Duration::from_secs(10));
        std::thread::sleep(Duration::from_millis(10));
    }
    frame(
        &ctx,
        &mut app,
        1180,
        780,
        vec![Event::Key {
            key: Key::Enter,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::default(),
        }],
    );
    for _ in 0..3 {
        frame(&ctx, &mut app, 1180, 780, vec![]);
    }
    let quiz = app.quiz.as_ref().unwrap();
    assert_eq!(quiz.questions[0].pick, Some(1));
    assert_eq!(quiz.index, 0);
    assert_eq!(
        app.library
            .learning
            .history
            .values()
            .map(|c| c.answered)
            .sum::<u64>(),
        1
    );
}
