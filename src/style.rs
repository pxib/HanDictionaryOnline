use egui::*;

pub const INK: Color32 = rgb(32, 44, 57);
pub const MUTED: Color32 = rgb(94, 105, 117);
pub const RED: Color32 = rgb(198, 63, 44);
pub const PALE: Color32 = rgb(254, 240, 235);
pub const LINE: Color32 = rgb(227, 226, 221);
pub const BG: Color32 = rgb(249, 249, 246);
pub const WHITE: Color32 = Color32::WHITE;
pub const GREEN: Color32 = rgb(33, 119, 95);
pub fn dropdown(
    ui: &mut Ui,
    id: &'static str,
    configure: impl FnOnce(ComboBox<'static>) -> ComboBox<'static>,
    contents: impl FnOnce(&mut Ui),
) {
    let button_id = ui.make_persistent_id(IdSalt::new(id));
    let popup_id = button_id.with("popup");
    let open = ComboBox::is_open(ui.ctx(), button_id);
    let motion = ui.style().animation_time > 0.;
    let progress = if motion {
        ui.ctx().animate_bool_with_time_and_easing(
            button_id.with("open"),
            open,
            0.2,
            emath::easing::cubic_out,
        )
    } else {
        f32::from(open)
    };
    // ComboBox places its popup in a separate area and can flip it above the button.
    let menu = AreaState::load(ui.ctx(), popup_id);
    let menu_above = menu
        .zip(ui.ctx().read_response(button_id))
        .is_some_and(|(menu, button)| menu.rect().center().y < button.rect.center().y);
    let rounded_top = CornerRadius {
        nw: 7,
        ne: 7,
        ..Default::default()
    };
    let rounded_bottom = CornerRadius {
        sw: 7,
        se: 7,
        ..Default::default()
    };
    let (button_radius, menu_radius) = if menu_above {
        (rounded_bottom, rounded_top)
    } else {
        (rounded_top, rounded_bottom)
    };
    let hovered = ui.ctx().read_response(button_id).is_some_and(|response| {
        response.hovered() || response.has_focus() || response.is_pointer_button_down_on()
    });
    let hover = if motion {
        ui.ctx()
            .animate_bool_with_time(button_id.with("hover"), hovered, 0.14)
    } else {
        f32::from(hovered)
    };
    let fill = WHITE
        .lerp_to_gamma(rgb(255, 247, 243), hover)
        .lerp_to_gamma(PALE, progress);
    let border = rgb(211, 211, 204).lerp_to_gamma(RED, hover.max(progress));
    let style = ui.style_mut();
    style.spacing.button_padding = vec2(9., 5.);
    let visuals = &mut style.visuals;
    visuals.window_fill = WHITE;
    visuals.window_stroke = Stroke::new(1., LINE);
    visuals.window_corner_radius = 9.into();
    visuals.selection.bg_fill = PALE;
    visuals.selection.stroke = Stroke::new(1., RED);
    let widgets = &mut visuals.widgets;
    for state in [
        &mut widgets.inactive,
        &mut widgets.hovered,
        &mut widgets.active,
        &mut widgets.open,
    ] {
        state.corner_radius = 7.into();
        state.weak_bg_fill = fill;
        state.bg_stroke = Stroke::new(1., border);
        state.fg_stroke.color = INK;
    }

    widgets.open.corner_radius = button_radius;
    if !open && progress > 0. {
        // Keep the field connected until the last slice of the menu retracts.
        widgets.inactive = widgets.open;
        widgets.hovered = widgets.open;
        widgets.active = widgets.open;
    }
    let combo = configure(ComboBox::from_id_salt(id))
        .popup_style(style::StyleModifier::new(move |style| {
            let visuals = &mut style.visuals;
            visuals.menu_corner_radius = menu_radius;
            visuals.window_fill = WHITE;
            visuals.window_stroke = Stroke::new(1., RED);
            visuals.popup_shadow.offset = [0, if menu_above { -4 } else { 4 }];
        }))
        .icon(move |ui, rect, _, _| {
            let center = rect.center();
            let rotation = emath::Rot2::from_angle(std::f32::consts::PI * progress);
            ui.painter().add(Shape::line(
                vec![
                    center + rotation * vec2(-4., -2.),
                    center + rotation * vec2(0., 2.),
                    center + rotation * vec2(4., -2.),
                ],
                Stroke::new(1.8, RED),
            ));
        });

    let mut clip = Rect::EVERYTHING;
    if progress < 1.
        && let Some(menu) = menu
    {
        let r = menu.rect();
        if menu_above {
            clip.min.y = r.bottom() - progress * r.height();
        } else {
            clip.max.y = r.top() + progress * r.height();
        }
    }
    let shown = combo.show_ui(ui, |ui| {
        ui.shrink_clip_rect(clip);
        contents(ui);
    });

    // egui removes the popup immediately on dismissal. Replay only its paint
    // during the closing wipe so dismissed choices cannot receive input.
    let ctx = ui.ctx();
    let layer = LayerId::new(Order::Foreground, popup_id);
    if motion && shown.inner.is_some() {
        let snapshot = ctx.graphics_mut(|graphics| {
            let list = graphics.entry(layer);
            let snapshot = list.clone();
            if progress < 1. {
                let count = list.all_entries().len();
                for i in 0..count {
                    list.mutate_shape(layers::ShapeIdx(i), |entry| {
                        entry.clip_rect = entry.clip_rect.intersect(clip);
                    });
                }
            }
            snapshot
        });
        ctx.data_mut(|data| data.insert_temp(popup_id, snapshot));
    } else if progress > 0. && motion {
        if let Some(list) = ctx.data(|data| data.get_temp::<layers::PaintList>(popup_id)) {
            // The modal also uses Foreground. Keep the dismissed popup above it during replay.
            ctx.move_to_top(layer);
            let painter = ctx.layer_painter(layer);
            for entry in list.all_entries() {
                painter
                    .with_clip_rect(clip.intersect(entry.clip_rect))
                    .add(entry.shape.clone());
            }
        }
    } else {
        ctx.data_mut(|data| data.remove::<layers::PaintList>(popup_id));
    }
}

#[test]
fn dropdown_wipes_in_and_out() {
    let ctx = Context::default();
    for above in [false, true] {
        let mut popup = Id::NULL;
        let mut frame = |time: f64, toggle: Option<bool>| {
            let mut output = ctx.run_ui(
                RawInput {
                    screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320., 220.))),
                    time: Some(time),
                    ..Default::default()
                },
                |ui| {
                    if above {
                        ui.add_space(180.);
                    }
                    popup = ui.make_persistent_id(IdSalt::new("test")).with("popup");
                    match toggle {
                        Some(true) => Popup::open_id(&ctx, popup),
                        Some(false) => Popup::close_id(&ctx, popup),
                        None => {}
                    }
                    dropdown(
                        ui,
                        "test",
                        |combo| combo.selected_text("One"),
                        |ui| {
                            dropdown_item(ui, true, "One");
                            dropdown_item(ui, false, "Two");
                        },
                    );
                },
            );
            output.textures_delta.clear();
            let menu = AreaState::load(&ctx, popup)
                .map(|area| area.rect())
                .unwrap_or(Rect::NOTHING);
            output
                .shapes
                .iter()
                .filter_map(|entry| match &entry.shape {
                    Shape::Rect(r) if r.rect.height() > 60. => {
                        let visible = r.rect.intersect(entry.clip_rect);
                        if visible.is_positive() {
                            let edge = if above {
                                visible.bottom() - menu.bottom()
                            } else {
                                visible.top() - menu.top()
                            };
                            assert!(edge.abs() < 9., "{visible:?} {menu:?}");
                        }
                        Some(visible.height())
                    }
                    _ => None,
                })
                .fold(0.0, f32::max)
        };
        frame(0., None);
        frame(0.01, Some(true));
        frame(0.03, None);
        let opening = frame(0.06, None);
        let full = frame(0.3, None);
        let closing = frame(0.32, Some(false));
        let closed = frame(0.6, None);
        assert!(0. < opening && opening < full, "{opening} / {full}");
        assert!(0. < closing && closing < full, "{closing} / {full}");
        assert_eq!(closed, 0.);
        set_animations(&ctx, false);
        frame(0.7, Some(true));
        assert_eq!(frame(0.71, None), full);
        assert_eq!(frame(0.72, Some(false)), 0.);
        set_animations(&ctx, true);
    }
}

pub fn dropdown_value<T: PartialEq>(ui: &mut Ui, current: &mut T, value: T, label: &str) {
    if dropdown_item(ui, *current == value, label).clicked() {
        *current = value;
    }
}

pub fn dropdown_item(ui: &mut Ui, selected: bool, label: &str) -> Response {
    let face = if selected { bold(15.) } else { font(15.) };
    let color = if selected { RED } else { INK };
    let galley = ui.painter().layout_no_wrap(label.to_owned(), face, color);
    let width = ui.available_width().max(galley.size().x + 40.);
    let (r, response) = ui.allocate_exact_size(vec2(width, 34.), Sense::click());
    let response = response.on_hover_cursor(CursorIcon::PointingHand);
    response.widget_info(|| WidgetInfo::selected(Role::Button, ui.is_enabled(), selected, label));

    let fill = if selected {
        hover_color(&response, PALE, rgb(252, 228, 219))
    } else {
        hover_color(&response, WHITE, rgb(255, 247, 243))
    };
    ui.painter().rect_filled(r.shrink2(vec2(0., 1.)), 6., fill);
    if selected {
        icon(ui, Icon::Check, r.left_center() + vec2(15., 0.), 15., RED);
    }
    ui.painter().galley(
        r.left_center() + vec2(30., -galley.size().y / 2.),
        galley,
        color,
    );
    response
}

pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

fn system_font(path: &str) -> std::io::Result<FontData> {
    #[cfg(windows)]
    {
        use std::{fs::File, os::windows::fs::OpenOptionsExt, sync::Arc};

        struct MappedFont {
            bytes: memmap2::Mmap,
            _file: File,
        }
        impl AsRef<[u8]> for MappedFont {
            fn as_ref(&self) -> &[u8] {
                &self.bytes
            }
        }

        // Keep the read-only handle open to deny writes for the mapping's lifetime.
        const FILE_SHARE_READ: u32 = 1;
        if let Ok(file) = File::options().read(true).share_mode(FILE_SHARE_READ).open(path)
            // SAFETY: the system font is open without write or delete sharing.
            && let Ok(bytes) = unsafe { memmap2::Mmap::map(&file) }
        {
            return Ok(FontData::from_blob(
                Arc::new(MappedFont { bytes, _file: file }),
                0,
            ));
        }
    }
    std::fs::read(path).map(FontData::from_owned)
}

pub fn setup(ctx: &Context) {
    ctx.set_theme(Theme::Light);
    ctx.style_mut_of(Theme::Light, |s| {
        s.visuals.override_text_color = Some(INK);
        s.visuals.selection.bg_fill = rgb(249, 207, 191);
        s.spacing.item_spacing = Vec2::ZERO;
    });
    let mut defs = FontDefinitions::default();
    let root = std::env::var("WINDIR").unwrap_or_else(|_| "C:/Windows".into());
    let mut fallback = defs.families[&FontFamily::Proportional].clone();
    let paths = [
        ("jp", "meiryo.ttc"),
        ("mincho", "yumindb.ttf"),
        ("sans", "segoeui.ttf"),
        ("bold", "seguisb.ttf"),
        ("title", "georgiab.ttf"),
    ];
    for (name, file) in paths {
        let face = system_font(&format!("{root}/Fonts/{file}")).or_else(|err| {
            if name != "jp" {
                return Err(err);
            }
            [
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
                "/usr/share/fonts/truetype/fonts-japanese-gothic.ttf",
            ]
            .iter()
            .find_map(|p| system_font(p).ok())
            .ok_or(err)
        });
        if let Ok(mut face) = face {
            // Yu Mincho and Meiryo have extra space below the baseline.
            face.tweak.y_offset_factor = match name {
                "mincho" => 0.23,
                "jp" => 0.08,
                _ => 0.,
            };
            defs.font_data.insert(name.into(), face.into());
            if name == "jp" {
                fallback.push(name.into());
            }
            if name == "sans" {
                fallback.insert(0, name.into());
            }
        }
    }
    // Use an optional historical-kana font after the ordinary Japanese fonts.
    let rare_font = "BabelStoneHan.ttf";
    let mut rare_paths = vec![format!("{root}/Fonts/{rare_font}")];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        rare_paths.push(format!("{local}/Microsoft/Windows/Fonts/{rare_font}"));
    }
    for path in rare_paths {
        if let Ok(face) = system_font(&path) {
            defs.font_data.insert("historical kana".into(), face.into());
            fallback.push("historical kana".into());
            break;
        }
    }
    defs.families
        .insert(FontFamily::Proportional, fallback.clone());
    for name in ["title", "bold", "mincho"] {
        let mut faces = fallback.clone();
        if defs.font_data.contains_key(name) {
            faces.insert(0, name.into());
        }
        defs.families.insert(FontFamily::Name(name.into()), faces);
    }
    ctx.set_fonts(defs);
}

pub fn banner_texture(ctx: &Context) -> TextureHandle {
    let bytes: &[u8] = if ctx.pixels_per_point() > 1.0 {
        include_bytes!(concat!(env!("OUT_DIR"), "/fuji-2.png"))
    } else {
        include_bytes!(concat!(env!("OUT_DIR"), "/fuji-1.png"))
    };
    let mut art = image::load_from_memory(bytes).unwrap().into_rgba8();
    fade_artwork_left_edge(&mut art);
    let size = [art.width() as usize, art.height() as usize];
    ctx.load_texture(
        "fuji",
        ColorImage::from_rgba_unmultiplied(size, art.as_raw()),
        TextureOptions::LINEAR,
    )
}

fn fade_artwork_left_edge(art: &mut image::RgbaImage) {
    // Reach full opacity a quarter of the way across, with a smooth slope at both ends.
    let fade_end = art.width().saturating_sub(1).div_ceil(4).max(1);
    for (x, _, pixel) in art.enumerate_pixels_mut() {
        if x >= fade_end {
            continue;
        }
        let t = x as f32 / fade_end as f32;
        let opacity = t * t * (3. - 2. * t);
        // Keep straight RGB intact and preserve any transparency in the source artwork.
        pixel[3] = (pixel[3] as f32 * opacity).round() as u8;
    }
}

#[cfg(test)]
mod banner_texture_tests {
    use super::fade_artwork_left_edge;
    use image::{Rgba, RgbaImage};

    #[test]
    fn left_fade_is_smooth_and_preserves_rgb_and_source_alpha() {
        let mut art = RgbaImage::from_fn(17, 2, |_, y| {
            Rgba([120, 160, 200, if y == 0 { 255 } else { 128 }])
        });
        let original = art.clone();
        fade_artwork_left_edge(&mut art);

        assert_eq!(art.dimensions(), original.dimensions());
        for (y, expected) in [[0, 40, 128, 215, 255], [0, 20, 64, 108, 128]]
            .into_iter()
            .enumerate()
        {
            for (x, alpha) in expected.into_iter().enumerate() {
                assert_eq!(art.get_pixel(x as u32, y as u32)[3], alpha);
            }
        }
        for (x, y, pixel) in art.enumerate_pixels() {
            let source = original.get_pixel(x, y);
            assert_eq!(&pixel.0[..3], &source.0[..3]);
            if x >= 4 {
                assert_eq!(pixel, source, "pixels beyond the fade must not change");
            }
        }
    }

    #[test]
    fn left_fade_handles_empty_and_narrow_textures() {
        for width in [0, 1, 2] {
            let mut art = RgbaImage::from_pixel(width, 1, Rgba([120, 160, 200, 255]));
            fade_artwork_left_edge(&mut art);
            assert_eq!(art.dimensions(), (width, 1));
            if width > 0 {
                assert_eq!(art.get_pixel(0, 0)[3], 0);
            }
            if width > 1 {
                assert_eq!(art.get_pixel(width - 1, 0)[3], 255);
            }
        }
    }
}

pub fn font(size: f32) -> FontId {
    FontId::proportional(size)
}
fn family(name: &'static str, size: f32) -> FontId {
    FontId::new(size, FontFamily::Name(name.into()))
}
pub fn bold(size: f32) -> FontId {
    family("bold", size)
}
pub fn title(size: f32) -> FontId {
    family("title", size)
}
pub fn jp(size: f32) -> FontId {
    family("mincho", size)
}
pub fn rect(pos: Pos2, w: f32, h: f32) -> Rect {
    Rect::from_min_size(pos, vec2(w, h))
}
pub fn row(ui: &mut Ui, h: f32) -> Rect {
    ui.allocate_exact_size(vec2(ui.available_width(), h), Sense::hover())
        .0
}

pub fn inflection_breakdown(ui: &mut Ui, found: &crate::data::InflectionMatch) {
    if found.analyses.is_empty() {
        return;
    }
    Frame::new()
        .fill(PALE)
        .stroke(Stroke::new(1., LINE))
        .corner_radius(8)
        .inner_margin(12)
        .show(ui, |ui| inflection_breakdown_content(ui, found));
}

pub fn inflection_breakdown_content(ui: &mut Ui, found: &crate::data::InflectionMatch) {
    let mut line = |value: &str, f: FontId, color: Color32| {
        let galley = ui
            .painter()
            .layout(value.to_owned(), f, color, ui.available_width());
        let area = row(ui, galley.size().y);
        ui.painter().galley(area.min, galley, color);
    };
    line(&format!("Matched form · {}", found.surface), bold(15.), RED);
    for analysis in &found.analyses {
        line(&analysis.label, bold(14.), INK);
        line(&analysis.chain.join(" → "), jp(15.), MUTED);
    }
}
pub fn text(ui: &Ui, pos: Pos2, s: &str, f: FontId, c: Color32) -> Rect {
    ui.painter().text(pos, Align2::LEFT_CENTER, s, f, c)
}
pub fn center(ui: &Ui, pos: Pos2, s: &str, f: FontId, c: Color32) {
    ui.painter().text(pos, Align2::CENTER_CENTER, s, f, c);
}
pub fn fit(ui: &Ui, r: Rect, s: &str, mut f: FontId, c: Color32) {
    let width = ui
        .painter()
        .layout_no_wrap(s.to_owned(), f.clone(), c)
        .size()
        .x;
    if width > r.width() {
        f.size = (f.size * r.width() / width).max(13.);
    }
    ui.painter()
        .with_clip_rect(r.intersect(ui.clip_rect()))
        .text(r.left_center(), Align2::LEFT_CENTER, s, f, c);
}
// Match written kana to the reading, leaving furigana over kanji groups.
pub(crate) fn ruby_parts<'a>(term: &'a str, reading: &str) -> Vec<(&'a str, String)> {
    use wana_kana::{ConvertJapanese, IsJapaneseChar};
    let is_kanji = |ch: char| ch.is_kanji() || ch == '\u{3005}';
    if reading.is_empty() || !term.chars().any(is_kanji) || term == reading {
        return vec![(term, String::new())];
    }
    let reading = reading.to_hiragana();
    let fallback = || vec![(term, reading.clone())];
    let mut runs = Vec::new();
    let mut start = 0;
    let mut previous = term.chars().next().map(is_kanji).unwrap_or(false);
    for (index, ch) in term.char_indices() {
        let kanji = is_kanji(ch);
        if kanji != previous {
            runs.push((&term[start..index], previous));
            start = index;
            previous = kanji;
        }
    }
    runs.push((&term[start..], previous));
    let mut remaining = reading.as_str();
    let mut result = Vec::new();
    for (i, &(base, kanji)) in runs.iter().enumerate() {
        if !kanji {
            let Some(rest) = remaining.strip_prefix(&base.to_hiragana()) else {
                return fallback();
            };
            remaining = rest;
            result.push((base, String::new()));
            continue;
        }
        let end = if let Some(&(next, _)) = runs.get(i + 1) {
            let anchor = next.to_hiragana();
            if i + 2 == runs.len() {
                let Some(prefix) = remaining.strip_suffix(&anchor) else {
                    return fallback();
                };
                prefix.len()
            } else {
                let mut matches = remaining.match_indices(&anchor).filter(|(n, _)| *n > 0);
                let Some((end, _)) = matches.next() else {
                    return fallback();
                };
                if matches.next().is_some() {
                    return fallback();
                }
                end
            }
        } else {
            remaining.len()
        };
        if end == 0 {
            return fallback();
        }
        result.push((base, remaining[..end].to_owned()));
        remaining = &remaining[end..];
    }
    if remaining.is_empty() {
        result
    } else {
        fallback()
    }
}

#[cfg(test)]
#[test]
fn furigana_matches_written_kana() {
    assert_eq!(
        ruby_parts("木漏れ日", "こもれび"),
        vec![
            ("木漏", "こも".into()),
            ("れ", "".into()),
            ("日", "び".into())
        ]
    );
    assert_eq!(
        ruby_parts("食べる", "たべる"),
        vec![("食", "た".into()), ("べる", "".into())]
    );
    assert_eq!(
        ruby_parts("今日", "きょう"),
        vec![("今日", "きょう".into())]
    );
    assert_eq!(
        ruby_parts("ありがとう", "ありがとう"),
        vec![("ありがとう", "".into())]
    );
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub enum FuriganaLayout {
    Headword,
    Left,
    Centered,
}

pub fn furigana(
    ui: &Ui,
    area: Rect,
    term: &str,
    reading: &str,
    size: f32,
    color: Color32,
    mode: FuriganaLayout,
) -> Rect {
    let centered = mode == FuriganaLayout::Centered;
    let parts = ruby_parts(term, reading);
    let rendered_reading = parts
        .iter()
        .map(|(base, ruby)| {
            if ruby.is_empty() {
                *base
            } else {
                ruby.as_str()
            }
        })
        .collect::<String>();
    use wana_kana::ConvertJapanese;
    let accent = (reading.is_empty() || rendered_reading.to_hiragana() == reading.to_hiragana())
        .then(|| crate::pitch::accent(term, reading))
        .flatten();
    let pitch = accent.map(|accent| crate::pitch::levels(&rendered_reading, accent));
    let headword = mode != FuriganaLayout::Left;
    let padded_ruby = headword && pitch.is_some();
    let kana_only = pitch.is_some() && parts.iter().all(|(_, ruby)| ruby.is_empty());
    let final_drop = accent.is_some_and(|accent| {
        accent > 0 && accent == crate::pitch::mora_count(&rendered_reading.to_hiragana())
    });
    let space = if pitch.is_some() {
        crate::pitch::SPACE
    } else {
        0.
    };
    let gap = if parts.iter().any(|(_, ruby)| !ruby.is_empty()) {
        space * 2.
    } else {
        0.
    };
    let painter = ui.painter().with_clip_rect(area.intersect(ui.clip_rect()));
    let show = ui.ctx().data(|d| {
        d.get_temp::<bool>(Id::unique("show_romaji"))
            .unwrap_or(true)
    });
    let roman = if show {
        let id = Id::unique(("romaji", term, reading));
        ui.ctx().data_mut(|d| {
            d.get_temp_mut_or_insert_with(id, || crate::reference::segmented_romaji(term, reading))
                .clone()
        })
    } else {
        String::new()
    };
    let roman_layout = |size: f32| {
        let mut job =
            egui::text::LayoutJob::simple_singleline(roman.clone(), font(size * 0.49), MUTED);
        job.sections[0].format.extra_letter_spacing = size * 0.018;
        painter.layout_job(job)
    };
    let layout = |size: f32| {
        let mut offset = 0;
        let clearance = crate::pitch::ruby_horizontal_clearance(size * 0.43);
        let galleys = parts
            .iter()
            .enumerate()
            .map(|(index, (base, ruby))| {
                let mut base = painter.layout_no_wrap((*base).to_owned(), jp(size), color);
                let mut ruby = painter.layout_no_wrap(ruby.clone(), jp(size * 0.43), RED);
                let has_ruby = !ruby.text().is_empty();
                let end = offset
                    + if has_ruby { ruby.text() } else { base.text() }
                        .chars()
                        .count();
                if padded_ruby
                    && has_ruby
                    && let Some(levels) = pitch.as_ref().and_then(|levels| levels.get(offset..end))
                {
                    ruby = crate::pitch::space_ruby(&painter, ruby, levels, size * 0.43);
                }
                if kana_only
                    && let Some(levels) = pitch.as_ref().and_then(|levels| levels.get(offset..end))
                {
                    base = crate::pitch::space_ruby(&painter, base, levels, size * 0.43);
                }
                offset = end;
                let mut width = base.size().x.max(ruby.size().x);
                if kana_only {
                    let ink = base.mesh_bounds;
                    let padding = clearance + 1.;
                    width = width.max(2. * (ink.right() + padding) - base.size().x);
                    width = width.max(base.size().x - 2. * (ink.left() - padding));
                }
                if padded_ruby && has_ruby && final_drop && index + 1 == parts.len() {
                    // The final drop sits just inside the right end of the cell.
                    width =
                        width.max(2. * (ruby.mesh_bounds.right() + clearance + 1.) - ruby.size().x);
                }
                (base, ruby, width)
            })
            .collect::<Vec<_>>();
        // Leave clearance for a connector at a change of annotation type.
        let mut leading = vec![0.; parts.len()];
        if pitch.is_some() {
            for index in 1..parts.len() {
                if parts[index].1.is_empty() == parts[index - 1].1.is_empty() {
                    continue;
                }
                leading[index] = crate::pitch::BASELINE_SPACE;
                if padded_ruby {
                    let (left_base, left_ruby, left_width) = &galleys[index - 1];
                    let (right_base, right_ruby, right_width) = &galleys[index];
                    let left = if left_ruby.text().is_empty() {
                        left_base
                    } else {
                        left_ruby
                    };
                    let right = if right_ruby.text().is_empty() {
                        right_base
                    } else {
                        right_ruby
                    };
                    let left_space = (left_width + left.size().x) / 2. - left.mesh_bounds.right();
                    let right_space =
                        (right_width - right.size().x) / 2. + right.mesh_bounds.left();
                    leading[index] =
                        leading[index].max(2. * (clearance - left_space.min(right_space)));
                }
            }
        }
        (galleys, leading)
    };
    let (mut galleys, mut leading) = layout(size);
    let mut romaji = roman_layout(size);
    let dimensions = |galleys: &[(
        std::sync::Arc<egui::Galley>,
        std::sync::Arc<egui::Galley>,
        f32,
    )],
                      leading: &[f32]| {
        let width = galleys.iter().map(|(_, _, w)| w).sum::<f32>() + leading.iter().sum::<f32>();
        let base = galleys
            .iter()
            .map(|(b, _, _)| b.size().y)
            .fold(0., f32::max);
        let ruby = galleys
            .iter()
            .filter(|(_, r, _)| !r.text().is_empty())
            .map(|(_, r, _)| r.size().y)
            .fold(0., f32::max);
        (width, base, ruby)
    };
    let (width, base, ruby) = dimensions(&galleys, &leading);
    let leading_width: f32 = leading.iter().sum();
    let roman_height = |g: &egui::Galley| if g.text().is_empty() { 0. } else { g.size().y };
    let scale = ((area.width() - leading_width).max(1.) / (width - leading_width).max(1.))
        .min(area.width() / romaji.size().x.max(1.))
        .min(
            (area.height() - space * 2. - gap).max(1.)
                / (base + ruby + roman_height(&romaji)).max(1.),
        )
        .min(1.);
    if scale < 1. {
        (galleys, leading) = layout(size * scale);
        romaji = roman_layout(size * scale);
    }
    let (width, base, ruby) = dimensions(&galleys, &leading);
    let height = base + ruby + roman_height(&romaji) + space * 2. + gap;
    let total_width = width.max(romaji.size().x);
    let left = if centered {
        area.center().x - total_width / 2.
    } else {
        area.left()
    };
    let mut x = if centered {
        area.center().x - width / 2.
    } else {
        left
    };
    let top = area.center().y - height / 2.;
    let bounds = rect(pos2(left, top), total_width, height);
    let base_top = top + space + ruby + gap;
    // Keep the ruby lines aligned across all furigana groups in the headword.
    let ruby_ink = galleys
        .iter()
        .filter(|(_, r, _)| !r.text().is_empty())
        .fold(Rect::NOTHING, |bounds, (_, r, _)| {
            bounds.union(r.mesh_bounds)
        });
    let ruby_top = if headword && ruby_ink.is_positive() {
        let base_ink_top = galleys
            .iter()
            .filter(|(_, r, _)| !r.text().is_empty())
            .map(|(b, _, _)| b.mesh_bounds.top())
            .fold(f32::INFINITY, f32::min);
        // Close the visual gap, including the room for the lower pitch line.
        // Font row heights include substantial whitespace above the kanji.
        let glyph_gap = 1. + size * scale * (7. / 47.);
        base_top + base_ink_top - ruby_ink.bottom() - glyph_gap
    } else {
        top + space
    };
    let mut contour = if padded_ruby && ruby_ink.is_positive() {
        crate::pitch::Contour::with_ruby_clearance(
            ruby_ink.translate(vec2(0., ruby_top)),
            size * scale * 0.43,
        )
    } else if kana_only {
        let ink = galleys.iter().fold(Rect::NOTHING, |bounds, (b, _, _)| {
            bounds.union(b.mesh_bounds)
        });
        crate::pitch::Contour::with_kana_clearance(ink.translate(vec2(0., base_top)), size * scale)
    } else {
        crate::pitch::Contour::default()
    };
    let mut offset = 0;
    for ((b, r, w), leading) in galleys.into_iter().zip(leading) {
        x += leading;
        let base_pos = pos2(x + (w - b.size().x) / 2., base_top);
        let ruby_pos = pos2(x + (w - r.size().x) / 2., ruby_top);
        let has_ruby = !r.text().is_empty();
        let (annotation, annotation_pos) = if !has_ruby {
            (&b, base_pos)
        } else {
            (&r, ruby_pos)
        };
        let end = offset + annotation.text().chars().count();
        if let Some(levels) = pitch.as_ref().and_then(|levels| levels.get(offset..end)) {
            contour.add(
                (0, has_ruby),
                annotation,
                annotation_pos,
                0,
                levels,
                x..x + w,
            );
        }
        offset = end;
        if has_ruby {
            painter.galley(ruby_pos, r, RED);
        }
        painter.galley(base_pos, b, color);
        x += w;
    }
    if !romaji.text().is_empty() {
        let roman_x = if centered {
            area.center().x - romaji.size().x / 2.
        } else {
            left
        };
        painter.galley(
            pos2(roman_x, top + ruby + base + space * 2. + gap),
            romaji,
            MUTED,
        );
    }
    if final_drop {
        contour.mark_final_drop();
    }
    contour.paint(&painter, Pos2::ZERO);
    bounds
}
pub fn set_show_romaji(ctx: &Context, show: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("show_romaji"), show));
}

#[cfg(test)]
#[test]
fn headword_pitch_clearance_scales_with_furigana() {
    let ctx = Context::default();
    let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
        setup(ui.ctx());
    });
    initial.textures_delta.clear();
    set_show_romaji(&ctx, false);
    for (mode, size) in [FuriganaLayout::Headword, FuriganaLayout::Centered]
        .into_iter()
        .flat_map(|mode| [47., 24.].map(|size| (mode, size)))
    {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            furigana(
                ui,
                rect(pos2(20., 20.), 200., 150.),
                "猫",
                "ねこ",
                size,
                INK,
                mode,
            );
        });
        output.textures_delta.clear();
        let ruby = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == "ねこ" => Some(text),
                _ => None,
            })
            .unwrap();
        let ink = ruby.galley.mesh_bounds.translate(ruby.pos.to_vec2());
        let kanji = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::Text(text) if text.galley.text() == "猫" => Some(text),
                _ => None,
            })
            .unwrap();
        let kanji_ink = kanji.galley.mesh_bounds.translate(kanji.pos.to_vec2());
        assert!((kanji_ink.top() - ink.bottom() - (1. + size * (7. / 47.))).abs() < 0.1);
        let mut horizontal = output.shapes.iter().filter_map(|shape| match &shape.shape {
            Shape::Path(path) if path.points.iter().all(|p| p.y == path.points[0].y) => {
                Some(path.points[0].y)
            }
            _ => None,
        });
        let upper = horizontal.next().unwrap();
        let lower = horizontal.next().unwrap();
        let target = size * 0.43 * (3.5 / 20.);
        assert!((ink.top() - upper - 0.6 - target).abs() < 0.1);
        assert!((lower - ink.bottom() - 0.6 - target).abs() < 0.1);
        let transition = output
            .shapes
            .iter()
            .find_map(|shape| match &shape.shape {
                Shape::LineSegment { points, .. } if points[0].x == points[1].x => {
                    Some(points[0].x)
                }
                _ => None,
            })
            .unwrap();
        let row = &ruby.galley.rows[0];
        let first = &row.glyphs[0];
        let second = &row.glyphs[1];
        let origin = ruby.pos.x + row.pos.x;
        let left = origin + first.pos.x + first.uv_rect.offset.x + first.uv_rect.size.x;
        let right = origin + second.pos.x + second.uv_rect.offset.x;
        let target = size * 0.43 * (2.5 / 20.);
        // Glyph positions can be rounded to physical pixels during layout.
        assert!(transition - left - 0.6 >= target - 0.5);
        assert!(right - transition - 0.6 >= target - 0.5);
    }
}

#[cfg(test)]
#[test]
fn kana_pitch_contour_follows_visible_glyphs() {
    let ctx = Context::default();
    let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
        setup(ui.ctx());
    });
    initial.textures_delta.clear();
    let size = 44.;
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        furigana(
            ui,
            rect(pos2(20., 20.), 400., 110.),
            "こんにちは",
            "こんにちは",
            size,
            INK,
            FuriganaLayout::Centered,
        );
    });
    output.textures_delta.clear();
    let kana = output
        .shapes
        .iter()
        .find_map(|shape| match &shape.shape {
            Shape::Text(text) if text.galley.text() == "こんにちは" => Some(text),
            _ => None,
        })
        .unwrap();
    let ink = kana.galley.mesh_bounds.translate(kana.pos.to_vec2());
    let paths: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Path(path) => Some(path),
            _ => None,
        })
        .collect();
    let lower = paths[0].points[0].y;
    let upper = paths[1].points[0].y;
    let clearance = kana.galley.job.sections[0].format.font_id.size * 0.43 * (3.5 / 20.);
    assert!((ink.top() - upper - 0.6 - clearance).abs() < 0.1);
    assert!((lower - ink.bottom() - 0.6 - clearance).abs() < 0.1);
    let drop = paths[2];
    assert!(drop.points.iter().all(|p| p.x == drop.points[0].x));
    assert!(drop.points.last().unwrap().y - drop.points[0].y > 5.);
}

#[cfg(test)]
#[test]
fn final_ruby_pitch_drop_reaches_lower_line() {
    let ctx = Context::default();
    let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
        setup(ui.ctx());
    });
    initial.textures_delta.clear();
    for size in [24., 47.] {
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            furigana(
                ui,
                rect(pos2(20., 20.), 400., 120.),
                "明日",
                "あした",
                size,
                INK,
                FuriganaLayout::Centered,
            );
        });
        output.textures_delta.clear();
        let paths: Vec<_> = output
            .shapes
            .iter()
            .filter_map(|shape| match &shape.shape {
                Shape::Path(path) => Some(path),
                _ => None,
            })
            .collect();
        assert_eq!(paths.len(), 3);
        let drop = paths[2];
        assert!(drop.points.iter().all(|point| point.x == drop.points[0].x));
        assert_eq!(drop.points[0], *paths[1].points.last().unwrap());
        assert!((drop.points.last().unwrap().y - paths[0].points[0].y).abs() < 0.1);
    }
}

#[cfg(test)]
#[test]
fn mixed_pitch_contour_aligns_high_kana_with_low_ruby() {
    let ctx = Context::default();
    let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
        setup(ui.ctx());
    });
    initial.textures_delta.clear();
    let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
        furigana(
            ui,
            rect(pos2(20., 20.), 400., 120.),
            "楽しい",
            "たのしい",
            36.,
            INK,
            FuriganaLayout::Headword,
        );
    });
    output.textures_delta.clear();
    let lines: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            Shape::Path(path) if path.points.iter().all(|point| point.y == path.points[0].y) => {
                Some(path.points[0].y)
            }
            _ => None,
        })
        .collect();
    assert_eq!(lines.len(), 4);
    assert_eq!(lines[0], lines[2]);
    assert!(lines[1] < lines[0]);
    assert!(lines[3] > lines[2]);
}

#[cfg(test)]
#[test]
fn pitch_contour_connects_furigana_and_kana() {
    use egui_software_backend::{BufferMutRef, ColorFieldOrder, EguiSoftwareRender};
    let ctx = Context::default();
    let mut initial = ctx.run_ui(egui::RawInput::default(), |ui| {
        setup(ui.ctx());
    });
    set_show_romaji(&ctx, false);
    let mut renderer = EguiSoftwareRender::new(ColorFieldOrder::Rgba);
    let (width, height) = (800, 600);
    let mut pixels = vec![[0u8; 4]; width * height];
    renderer.render(
        &mut BufferMutRef::new(&mut pixels, width, height),
        &[],
        &initial.textures_delta,
        initial.pixels_per_point,
    );
    initial.textures_delta.clear();
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                Pos2::ZERO,
                vec2(width as f32, height as f32),
            )),
            ..Default::default()
        },
        |ui| {
            ui.painter().rect_filled(ui.max_rect(), 0., WHITE);
            for (i, (term, reading)) in [
                ("食べる", "たべる"),
                ("有難う", "ありがとう"),
                ("木漏れ日", "こもれび"),
                ("食うや食わず", "くうやくわず"),
            ]
            .into_iter()
            .enumerate()
            {
                furigana(
                    ui,
                    rect(pos2(20., i as f32 * 120.), 370., 120.),
                    term,
                    reading,
                    36.,
                    INK,
                    FuriganaLayout::Headword,
                );
                furigana(
                    ui,
                    rect(pos2(410., i as f32 * 120.), 360., 120.),
                    term,
                    reading,
                    20.,
                    INK,
                    FuriganaLayout::Headword,
                );
            }
            // The mockup is a phrase, not a single dictionary entry. Supply
            // its illustrated levels directly to exercise the same renderer.
            for (x, size) in [(20., 36.), (410., 20.)] {
                let painter = ui.painter();
                let ruby = painter.layout_no_wrap("しょうこ".into(), jp(size * 0.43), RED);
                let base = painter.layout_no_wrap("証拠".into(), jp(size), INK);
                let kana = painter.layout_no_wrap("ね".into(), jp(size), INK);
                let w = base.size().x.max(ruby.size().x);
                let top = 490. + (100. - ruby.size().y - base.size().y - 6.) / 2.;
                let ruby_pos = pos2(x + (w - ruby.size().x) / 2., top);
                let base_pos = pos2(x + (w - base.size().x) / 2., top + ruby.size().y + 6.);
                let kana_pos = pos2(x + w + crate::pitch::BASELINE_SPACE, base_pos.y);
                let mut contour = crate::pitch::Contour::default();
                contour.add(
                    (0, true),
                    &ruby,
                    ruby_pos,
                    0,
                    &[false, false, true, true],
                    x..x + w,
                );
                contour.add(
                    (0, false),
                    &kana,
                    kana_pos,
                    0,
                    &[false],
                    kana_pos.x..kana_pos.x + kana.size().x,
                );
                painter.galley(ruby_pos, ruby, RED);
                painter.galley(base_pos, base, INK);
                painter.galley(kana_pos, kana, INK);
                contour.paint(painter, Pos2::ZERO);
            }
        },
    );
    let paths: Vec<_> = output
        .shapes
        .iter()
        .filter_map(|shape| match &shape.shape {
            egui::Shape::Path(path) => Some(path),
            _ => None,
        })
        .collect();
    for (row, expected) in [2, 4, 3, 4, 3].into_iter().enumerate() {
        for column in 0..2 {
            let area = rect(pos2(column as f32 * 400., row as f32 * 120.), 400., 120.);
            let horizontal: Vec<_> = paths
                .iter()
                .filter(|path| {
                    area.contains(path.points[0])
                        && path.points.iter().all(|point| point.y == path.points[0].y)
                })
                .collect();
            assert_eq!(horizontal.len(), expected, "row {row}, column {column}");
            assert!(horizontal.iter().any(|path| path.points.len() >= 3));
            let vertical: Vec<_> = output
                .shapes
                .iter()
                .filter_map(|shape| match &shape.shape {
                    egui::Shape::LineSegment { points, .. }
                        if area.contains(points[0]) && points[0].x == points[1].x =>
                    {
                        Some(*points)
                    }
                    _ => None,
                })
                .collect();
            if row == 0 {
                assert_eq!(vertical.len(), 1);
            } else {
                assert!(vertical.len() >= 2);
            }
            if row == 4 {
                // In the supplied mockup the first step rises within ruby,
                // then a dashed connector descends to the ordinary kana.
                let first = horizontal[0].points.last().unwrap();
                let second = horizontal[1].points.last().unwrap();
                let solid: Vec<_> = vertical
                    .iter()
                    .filter(|line| line[0].x == first.x)
                    .collect();
                assert_eq!(solid.len(), 1);
                assert_eq!(solid[0][0], *first);
                assert_eq!(solid[0][1], horizontal[1].points[0]);
                let dashed: Vec<_> = vertical
                    .iter()
                    .filter(|line| line[0].x == second.x)
                    .collect();
                assert!(dashed.len() >= 2);
                assert_eq!(dashed[0][0], *second);
                assert_eq!(dashed.last().unwrap()[1], horizontal[2].points[0]);
                assert!(
                    dashed
                        .windows(2)
                        .all(|pair| pair[0][1].distance(pair[1][0]) > 0.)
                );
            }
        }
    }
    if std::env::var_os("KOTOBA_PREVIEWS").is_some() {
        let shapes = ctx.tessellate(output.shapes, output.pixels_per_point);
        renderer.render(
            &mut BufferMutRef::new(&mut pixels, width, height),
            &shapes,
            &output.textures_delta,
            output.pixels_per_point,
        );
        image::save_buffer(
            "target/pitch-preview.png",
            bytemuck::cast_slice(&pixels),
            width as u32,
            height as u32,
            image::ColorType::Rgba8,
        )
        .unwrap();
    }
    output.textures_delta.clear();
}

pub fn line(ui: &Ui, a: Pos2, b: Pos2) {
    ui.painter().line_segment([a, b], Stroke::new(1., LINE));
}
pub fn panel(ui: &Ui, r: Rect) {
    ui.painter()
        .rect_filled(r.translate(vec2(0., 2.)), 14, Color32::from_black_alpha(5));
    ui.painter()
        .rect(r, 14, WHITE, Stroke::new(1., LINE), StrokeKind::Inside);
}

#[derive(Clone, Copy)]
pub enum Icon {
    Dashboard,
    Book,
    Lists,
    Quiz,
    Search,
    Plus,
    Next,
    Arrow,
    Back,
    Close,
    Shuffle,
    Sun,
    Info,
    History,
    Check,
    Trash,
    Pen,
    Copy,
    Speaker,
    Settings,
}
pub fn icon(ui: &Ui, icon: Icon, pos: Pos2, size: f32, c: Color32) {
    let p = ui.painter();
    let factor = size / 24.;
    let point = |x: f32, y: f32| pos + vec2(x - 12., y - 12.) * factor;
    let stroke = Stroke::new((1.9 * factor).max(1.35), c);
    let path = |coords: &[(f32, f32)]| {
        p.add(Shape::line(
            coords.iter().map(|&(x, y)| point(x, y)).collect(),
            stroke,
        ));
    };
    let ring = |x, y, r: f32| {
        p.circle_stroke(point(x, y), r * factor, stroke);
    };
    match icon {
        Icon::Dashboard => {
            for (x, y) in [(3., 3.), (13., 3.), (3., 13.), (13., 13.)] {
                p.rect_stroke(
                    Rect::from_min_size(point(x, y), vec2(7., 7.) * factor),
                    1,
                    stroke,
                    StrokeKind::Middle,
                );
            }
        }
        Icon::Speaker => {
            path(&[
                (3., 9.),
                (7., 9.),
                (12., 4.),
                (12., 20.),
                (7., 15.),
                (3., 15.),
                (3., 9.),
            ]);
            path(&[(16., 8.), (18., 10.), (18., 14.), (16., 16.)]);
            path(&[(19., 4.), (22., 8.), (23., 12.), (22., 16.), (19., 20.)]);
        }
        Icon::Book => {
            path(&[
                (12., 6.),
                (8., 4.),
                (2., 4.),
                (2., 19.),
                (8., 19.),
                (12., 21.),
                (16., 19.),
                (22., 19.),
                (22., 4.),
                (16., 4.),
                (12., 6.),
                (12., 21.),
            ]);
        }
        Icon::Lists => {
            path(&[(3., 3.), (17., 3.), (17., 17.), (3., 17.), (3., 3.)]);
            path(&[(7., 21.), (21., 21.), (21., 7.)]);
            path(&[(6., 8.), (14., 8.)]);
            path(&[(6., 12.), (12., 12.)]);
        }
        Icon::Quiz => {
            path(&[(1., 9.), (12., 4.), (23., 9.), (12., 14.), (1., 9.)]);
            path(&[(5., 11.), (5., 17.), (12., 20.), (19., 17.), (19., 11.)]);
            path(&[(22., 10.), (22., 17.)]);
        }
        Icon::Search => {
            ring(10., 10., 7.);
            path(&[(15., 15.), (22., 22.)]);
        }
        Icon::Plus => {
            path(&[(4., 12.), (20., 12.)]);
            path(&[(12., 4.), (12., 20.)]);
        }
        Icon::Next => path(&[(9., 5.), (16., 12.), (9., 19.)]),
        Icon::Arrow => {
            path(&[(3., 12.), (21., 12.)]);
            path(&[(14., 5.), (21., 12.), (14., 19.)]);
        }
        Icon::Back => {
            path(&[(3., 12.), (21., 12.)]);
            path(&[(10., 5.), (3., 12.), (10., 19.)]);
        }
        Icon::Close => {
            path(&[(5., 5.), (19., 19.)]);
            path(&[(5., 19.), (19., 5.)]);
        }
        Icon::Shuffle => {
            path(&[(2., 6.), (6., 6.), (9.5, 10.)]);
            path(&[(14., 14.), (17., 18.), (22., 18.)]);
            path(&[(2., 18.), (6., 18.), (17., 6.), (22., 6.)]);
            for y in [6., 18.] {
                path(&[(18., y - 3.5), (22., y), (18., y + 3.5)]);
            }
        }
        Icon::Sun => {
            ring(12., 12., 5.);
            for i in 0..8 {
                let v = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * factor;
                p.line_segment([pos + v * 8., pos + v * 11.5], stroke);
            }
        }
        Icon::Info => {
            ring(12., 12., 9.5);
            path(&[(12., 10.5), (12., 17.)]);
            p.circle_filled(point(12., 7.5), 1.3 * factor, c);
        }
        Icon::History => {
            ring(12., 12., 9.);
            path(&[(12., 6.), (12., 12.), (16., 15.)]);
        }
        Icon::Check => path(&[(3., 12.), (9., 18.), (21., 5.)]),
        Icon::Trash => {
            path(&[(2., 6.), (22., 6.)]);
            path(&[(9., 5.), (9., 3.), (15., 3.), (15., 5.)]);
            path(&[(5., 6.), (7., 21.), (17., 21.), (19., 6.)]);
        }
        Icon::Pen => path(&[
            (3., 21.),
            (4., 16.),
            (17., 3.),
            (21., 7.),
            (8., 20.),
            (3., 21.),
        ]),

        Icon::Copy => {
            path(&[(8., 8.), (21., 8.), (21., 21.), (8., 21.), (8., 8.)]);
            path(&[(16., 5.), (16., 3.), (3., 3.), (3., 16.), (5., 16.)]);
        }
        Icon::Settings => {
            ring(12., 12., 3.);
            ring(12., 12., 8.);
            for i in 0..8 {
                let direction = Vec2::angled(i as f32 * std::f32::consts::FRAC_PI_4) * factor;
                p.line_segment([pos + direction * 8., pos + direction * 11.], stroke);
            }
        }
    }
}
pub fn set_animations(ctx: &Context, enabled: bool) {
    ctx.global_style_mut(|s| s.animation_time = if enabled { 0.16 } else { 0. });
    ctx.clear_animations();
}

// Reuse one animation slot per surface, including on repeated searches and opens.
pub fn entrance(ctx: &Context, name: &'static str, restart: bool, seconds: f32) -> f32 {
    if ctx.global_style().animation_time == 0. {
        return 1.;
    }
    let id = Id::unique(name);
    if restart {
        ctx.animate_value_with_time(id, 0., 0.);
    }
    emath::easing::cubic_out(ctx.animate_value_with_time(id, 1., seconds))
}

fn interaction(response: &Response) -> (f32, f32) {
    let ctx = &response.ctx;
    let hovered = response.hovered() || response.has_focus();
    let pressed = response.is_pointer_button_down_on();
    if ctx.global_style().animation_time == 0. {
        return (hovered as u8 as f32, pressed as u8 as f32);
    }
    (
        ctx.animate_bool_with_time(response.id.with("hover"), hovered, 0.14),
        ctx.animate_bool_with_time(response.id.with("press"), pressed, 0.12),
    )
}

pub fn hover_color(response: &Response, normal: Color32, highlight: Color32) -> Color32 {
    let (hover, press) = interaction(response);
    normal
        .lerp_to_gamma(highlight, hover)
        .lerp_to_gamma(INK, press * 0.12)
}

pub fn check_box(ui: &mut Ui, area: Rect, checked: &mut bool, label: &str, size: f32) -> Response {
    let mut response = hit(ui, area);
    if response.clicked() {
        *checked = !*checked;
        response.mark_changed();
    }
    response.widget_info(|| {
        WidgetInfo::selected(Role::CheckBox, ui.is_enabled(), *checked, label)
    });

    let square = Rect::from_center_size(area.left_center() + vec2(10., 0.), Vec2::splat(20.));
    if *checked {
        let fill = hover_color(&response, RED, rgb(173, 52, 36));
        ui.painter().rect_filled(square, 5, fill);
        icon(ui, Icon::Check, square.center(), 17., WHITE);
    } else {
        ui.painter().rect(
            square,
            5,
            hover_color(&response, WHITE, PALE),
            Stroke::new(1.5, hover_color(&response, MUTED, RED)),
            StrokeKind::Inside,
        );
    }
    if response.has_focus() {
        ui.painter().rect_stroke(
            square.expand(3.), 7, Stroke::new(1., RED), StrokeKind::Outside,
        );
    }
    let caption = Rect::from_min_max(area.min + vec2(28., 0.), area.max);
    fit(ui, caption, label, font(size), INK);
    response
}

pub fn hit(ui: &mut Ui, r: Rect) -> Response {
    let id = ui.next_auto_id();
    ui.skip_ahead_auto_ids(1);
    ui.interact(r, id, Sense::click())
        .on_hover_cursor(CursorIcon::PointingHand)
}
#[derive(Clone, Copy)]
pub enum ButtonStyle {
    Primary,
    Outline,
    Plain,
}
pub fn button(ui: &mut Ui, r: Rect, label: &str, i: Option<Icon>, style: ButtonStyle) -> bool {
    let response = hit(ui, r);
    let (hover, press) = interaction(&response);
    let (fill, stroke, c) = match style {
        ButtonStyle::Primary => (
            RED.lerp_to_gamma(rgb(173, 52, 36), hover),
            Color32::TRANSPARENT,
            WHITE,
        ),
        ButtonStyle::Outline => (
            WHITE.lerp_to_gamma(PALE, hover),
            LINE.lerp_to_gamma(RED, hover),
            INK.lerp_to_gamma(RED, hover),
        ),
        ButtonStyle::Plain => (
            rgb(242, 242, 238).gamma_multiply(hover),
            Color32::TRANSPARENT,
            MUTED.lerp_to_gamma(INK, hover),
        ),
    };
    let fill = fill.lerp_to_gamma(INK, press * 0.12);
    ui.painter().rect(
        r.shrink(press),
        8,
        fill,
        Stroke::new(1., stroke),
        StrokeKind::Inside,
    );
    let f = bold(if r.height() >= 42. { 16. } else { 14.5 });
    let w = ui
        .painter()
        .layout_no_wrap(label.to_string(), f.clone(), c)
        .size()
        .x;
    let extra = if i.is_some() && !label.is_empty() {
        24.
    } else {
        0.
    };
    if let Some(i) = i {
        icon(ui, i, r.center() - vec2(w * 0.5 + extra * 0.15, 0.), 18., c);
    }
    center(ui, r.center() + vec2(extra / 2., 0.), label, f, c);
    response.clicked()
}
pub fn edit(ui: &mut Ui, r: Rect, id: &str, value: &mut String, hint: &str) -> Response {
    let focus = ui.memory(|m| m.has_focus(Id::unique(id)));
    ui.painter().rect(
        r,
        8,
        WHITE,
        Stroke::new(1., if focus { RED } else { LINE }),
        StrokeKind::Inside,
    );
    ui.place(
        r.shrink2(vec2(12., 3.)),
        TextEdit::singleline(value)
            .id(Id::unique(id))
            .hint_text(hint.to_owned())
            .char_limit(60)
            .frame(Frame::NONE)
            .font(font(16.))
            .align(egui::Align2::LEFT_CENTER),
    )
}
