use super::input::Action;
use super::*;

mod kana;
mod radicals;

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Tab {
    Kana,
    Radicals,
}

pub(super) struct Charts {
    tab: Tab,
    katakana: bool,
    rare_kana: bool,
    radicals: radicals::Browser,
    draft: String,
}

impl App {
    pub(super) fn charts_dialog(
        &mut self,
        ctx: &Context,
        mut charts: Charts,
        progress: f32,
    ) -> egui::LayerId {
        let id = Id::unique("character charts");
        let frame = Frame::new().fill(WHITE).inner_margin(22).corner_radius(16);
        let mut preview = None;
        let modal = dialogs::animated_modal(ctx, id, frame, progress, |ui| {
            charts.show(ui, &self.library, &mut preview)
        });
        if modal.should_close() {
            return modal.response.layer_id;
        }
        match modal.inner {
            Action::Cancel => {}
            Action::Stay => {
                if let Some(mut preview) = preview {
                    preview.return_to = Some(Box::new(charts));
                    self.open(Dialog::Strokes(preview));
                    ctx.request_repaint();
                } else {
                    self.dialog = Some(Dialog::Charts(charts));
                }
            }
            Action::Insert | Action::Search => self.accept_draft(ctx, charts.draft, modal.inner),
        }
        modal.response.layer_id
    }
}

impl Charts {
    pub(super) fn new(ctx: &Context, tab: Tab, draft: String) -> Self {
        input::reset(ctx);
        Self {
            tab,
            katakana: false,
            rare_kana: false,
            radicals: Default::default(),
            draft,
        }
    }

    fn show(
        &mut self,
        ui: &mut Ui,
        library: &Library,
        preview: &mut Option<strokes::Preview>,
    ) -> Action {
        let screen = ui.ctx().content_rect();
        ui.set_width((screen.width() - 76.).min(792.));
        let head = row(ui, 40.);
        line(ui, head.left_bottom(), head.right_bottom());
        for (i, (tab, label)) in [(Tab::Kana, "Kana chart"), (Tab::Radicals, "Radicals")]
            .into_iter()
            .enumerate()
        {
            let r = rect(head.min + vec2(i as f32 * 134., 0.), 126., 40.);
            let response = hit(ui, r);
            if response.clicked() {
                self.tab = tab;
            }
            let active = self.tab == tab;
            center(
                ui,
                r.center() - vec2(0., 3.),
                label,
                bold(19.),
                if active || response.hovered() {
                    RED
                } else {
                    MUTED
                },
            );
            if active {
                ui.painter().rect_filled(
                    rect(r.left_bottom() - vec2(0., 3.), r.width(), 3.),
                    2,
                    RED,
                );
            }
        }
        let end = input::selection(ui.ctx(), self.draft.chars().count()).end.0;
        if let Some(ch) = self.draft.chars().nth(end.saturating_sub(1))
            && let Some(paths) = strokes::stroke_order(ch)
            && button(
                ui,
                rect(head.min + vec2(266., 2.), 142., 34.),
                &format!("Stroke order · {ch}"),
                None,
                Outline,
            )
        {
            *preview = Some(strokes::Preview::new(ch, paths(), library.animations));
        }
        if button(
            ui,
            rect(head.right_top() - vec2(34., 0.), 34., 34.),
            "",
            Some(Icon::Close),
            Plain,
        ) {
            return Action::Cancel;
        }
        let height = (screen.height() - 190.).clamp(200., 584.);
        ui.add_space(12.);
        let area = row(ui, height);
        let mut body = ui.new_child(UiBuilder::new().max_rect(area));
        let mut buffer = [0; 4];
        let chosen = match self.tab {
            Tab::Kana => {
                let toggle = rect(head.right_top() - vec2(270., 2.), 212., 34.);
                ui.painter().rect_filled(toggle, 8, BG);
                for (katakana, name) in [(false, "Hiragana"), (true, "Katakana")] {
                    let r = rect(
                        toggle.min + vec2(if katakana { 106. } else { 2. }, 2.),
                        104.,
                        30.,
                    );
                    let response = hit(ui, r);
                    if response.clicked() {
                        self.katakana = katakana;
                    }
                    if self.katakana == katakana {
                        ui.painter().rect_filled(r, 7, PALE);
                    }
                    center(
                        ui,
                        r.center(),
                        name,
                        bold(15.),
                        if self.katakana == katakana || response.hovered() {
                            RED
                        } else {
                            MUTED
                        },
                    );
                }
                kana::chart(
                    &mut body,
                    self.katakana,
                    library.show_romaji,
                    &mut self.rare_kana,
                )
            }
            Tab::Radicals => self
                .radicals
                .show(&mut body)
                .map(|ch| &*ch.encode_utf8(&mut buffer)),
        };
        if let Some(tile) = chosen {
            input::insert(ui.ctx(), &mut self.draft, tile);
        }
        ui.add_space(12.);
        input::footer(ui, &mut self.draft)
    }
}

// Use stable IDs for scrolled tiles and avoid a separate animation per glyph.
fn tile(ui: &mut Ui, r: Rect, key: impl egui::AsIdSalt, selected: bool) -> egui::Response {
    let response = ui
        .interact(r, ui.scope_id().with(key), egui::Sense::click())
        .on_hover_cursor(egui::CursorIcon::PointingHand);
    let active = selected || response.hovered() || response.has_focus();
    ui.painter().rect(
        r,
        7,
        if active { PALE } else { BG },
        Stroke::new(1., if active { RED } else { LINE }),
        StrokeKind::Inside,
    );
    response
}
