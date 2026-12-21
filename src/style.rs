use egui::*;

pub const INK: Color32 = rgb(32, 44, 57);
pub const MUTED: Color32 = rgb(94, 105, 117);
pub const RED: Color32 = rgb(198, 63, 44);
pub const PALE: Color32 = rgb(254, 240, 235);
pub const LINE: Color32 = rgb(227, 226, 221);
pub const BG: Color32 = rgb(249, 249, 246);
pub const WHITE: Color32 = Color32::WHITE;
pub const GREEN: Color32 = rgb(33, 119, 95);
pub const fn rgb(r: u8, g: u8, b: u8) -> Color32 {
    Color32::from_rgb(r, g, b)
}

pub fn setup(ctx: &Context) -> (TextureHandle, [u32; 2]) {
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
        let bytes = std::fs::read(format!("{root}/Fonts/{file}")).or_else(|err| {
            if name != "jp" {
                return Err(err);
            }
            [
                "/usr/share/fonts/opentype/noto/NotoSansCJK-Regular.ttc",
                "/System/Library/Fonts/ヒラギノ角ゴシック W3.ttc",
                "/usr/share/fonts/truetype/fonts-japanese-gothic.ttf",
            ]
            .iter()
            .find_map(|p| std::fs::read(p).ok())
            .ok_or(err)
        });
        if let Ok(bytes) = bytes {
            let mut face = FontData::from_owned(bytes);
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
    let art = image::load_from_memory(include_bytes!("../assets/fuji.png")).unwrap();
    let original_size = [art.width(), art.height()];
    let limit = ctx.input(|input| input.max_texture_side) as u32;
    let (width, height) = fit_texture_size(original_size[0], original_size[1], limit);
    let mut art = if [width, height] != original_size {
        art.resize_exact(width, height, image::imageops::FilterType::Lanczos3)
    } else {
        art
    }
    .into_rgba8();
    // Process once before upload; App retains this texture for every banner frame.
    fade_artwork_left_edge(&mut art);
    let size = [art.width() as usize, art.height() as usize];
    let texture = ctx.load_texture(
        "fuji",
        ColorImage::from_rgba_unmultiplied(size, art.as_raw()),
        TextureOptions::LINEAR,
    );
    (texture, original_size)
}

fn fit_texture_size(width: u32, height: u32, limit: u32) -> (u32, u32) {
    if width <= limit && height <= limit {
        return (width, height);
    }

    let scale = (limit as f64 / width as f64).min(limit as f64 / height as f64);
    let fit = |dimension: u32| ((dimension as f64 * scale).round() as u32).clamp(1, limit);
    (fit(width), fit(height))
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

pub fn furigana(
    ui: &Ui,
    area: Rect,
    term: &str,
    reading: &str,
    size: f32,
    color: Color32,
    centered: bool,
) -> Rect {
    let parts = ruby_parts(term, reading);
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
        parts
            .iter()
            .map(|(base, ruby)| {
                let base = painter.layout_no_wrap((*base).to_owned(), jp(size), color);
                let ruby = painter.layout_no_wrap(ruby.clone(), jp(size * 0.43), RED);
                let width = base.size().x.max(ruby.size().x);
                (base, ruby, width)
            })
            .collect::<Vec<_>>()
    };
    let mut galleys = layout(size);
    let mut romaji = roman_layout(size);
    let dimensions = |galleys: &[(
        std::sync::Arc<egui::Galley>,
        std::sync::Arc<egui::Galley>,
        f32,
    )]| {
        let width = galleys.iter().map(|(_, _, w)| w).sum::<f32>();
        let base = galleys
            .iter()
            .map(|(b, _, _)| b.size().y)
            .fold(0., f32::max);
        let ruby = galleys
            .iter()
            .filter(|(_, r, _)| !r.is_empty())
            .map(|(_, r, _)| r.size().y)
            .fold(0., f32::max);
        (width, base, ruby)
    };
    let (width, base, ruby) = dimensions(&galleys);
    let roman_height = |g: &egui::Galley| if g.is_empty() { 0. } else { g.size().y };
    let scale = (area.width() / width.max(romaji.size().x).max(1.))
        .min(area.height() / (base + ruby + roman_height(&romaji)).max(1.))
        .min(1.);
    if scale < 1. {
        galleys = layout(size * scale);
        romaji = roman_layout(size * scale);
    }
    let (width, base, ruby) = dimensions(&galleys);
    let height = base + ruby + roman_height(&romaji);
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
    for (b, r, w) in galleys {
        if !r.is_empty() {
            painter.galley(pos2(x + (w - r.size().x) / 2., top), r, RED);
        }
        painter.galley(pos2(x + (w - b.size().x) / 2., top + ruby), b, color);
        x += w;
    }
    if !romaji.is_empty() {
        let roman_x = if centered {
            area.center().x - romaji.size().x / 2.
        } else {
            left
        };
        painter.galley(pos2(roman_x, top + ruby + base), romaji, MUTED);
    }
    bounds
}
pub fn set_show_romaji(ctx: &Context, show: bool) {
    ctx.data_mut(|d| d.insert_temp(Id::unique("show_romaji"), show));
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
