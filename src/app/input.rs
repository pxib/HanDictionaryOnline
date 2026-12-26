use super::*;
use egui::{
    TextBuffer,
    text::{CCursor, CCursorRange, CharIndex},
};
use std::ops::Range;

pub(super) const QUERY_LIMIT: usize = 500;

pub(super) enum Action {
    Stay,
    Cancel,
    Insert,
    Search,
}

impl App {
    pub(super) fn accept_draft(&mut self, ctx: &Context, draft: String, action: Action) {
        self.query = draft;
        let id = Id::unique("query");
        let mut state = TextEdit::load_state(ctx, id).unwrap_or_default();
        state
            .cursor
            .set_char_range(Some(CCursorRange::one(CCursor::new(
                self.query.chars().count(),
            ))));
        state.store(ctx, id);
        if matches!(action, Action::Search) {
            self.search(ctx);
        } else {
            ctx.memory_mut(|m| m.request_focus(id));
        }
    }
}

fn draft_id() -> Id {
    Id::unique("search draft")
}

pub(super) fn reset(ctx: &Context) {
    TextEdit::store_state(ctx, draft_id(), Default::default());
}

pub(super) fn selection(ctx: &Context, len: usize) -> Range<CharIndex> {
    TextEdit::load_state(ctx, draft_id())
        .unwrap_or_default()
        .cursor
        .char_range()
        .unwrap_or_else(|| CCursorRange::one(CCursor::new(len)))
        .as_sorted_char_range()
}

/// Insert a whole tile (including two-kana sounds) or leave the draft untouched.
/// Return the replaced range so the handwriting pad can keep feedback aligned.
pub(super) fn insert(ctx: &Context, draft: &mut String, text: &str) -> Option<Range<usize>> {
    let len = draft.chars().count();
    let range = selection(ctx, len);
    let replaced = range.start.0..range.end.0;
    let added = text.chars().count();
    if len - replaced.len() + added > QUERY_LIMIT {
        return None;
    }
    draft.delete_char_range(range.clone());
    draft.insert_text(text, range.start);
    let mut state = TextEdit::load_state(ctx, draft_id()).unwrap_or_default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(
            replaced.start + added,
        ))));
    state.store(ctx, draft_id());
    ctx.request_repaint();
    Some(replaced)
}

pub(super) fn footer(ui: &mut Ui, draft: &mut String) -> Action {
    let footer = row(ui, 46.);
    let field = rect(footer.min, footer.width() - 234., 46.);
    ui.painter()
        .rect(field, 8, WHITE, Stroke::new(1., LINE), StrokeKind::Inside);
    let editor = rect(field.min + vec2(10., 2.), field.width() - 50., 42.);
    ui.place(
        editor,
        TextEdit::singleline(draft)
            .id(draft_id())
            .char_limit(QUERY_LIMIT)
            .frame(Frame::NONE)
            .align(egui::Align2::LEFT_CENTER)
            .font(font(18.))
            .hint_text("Search text"),
    );
    if !draft.is_empty()
        && button(
            ui,
            rect(field.right_top() + vec2(-38., 5.), 35., 36.),
            "",
            Some(Icon::Close),
            Plain,
        )
    {
        draft.clear();
        reset(ui.ctx());
    }
    if button(
        ui,
        rect(field.right_top() + vec2(12., 0.), 104., 46.),
        "Use text",
        None,
        Outline,
    ) {
        return Action::Insert;
    }
    let submit = rect(footer.right_top() - vec2(108., 0.), 108., 46.);
    if draft.trim().is_empty() {
        ui.painter().rect_filled(submit, 8, LINE);
        center(ui, submit.center(), "Search", bold(16.), MUTED);
    } else if button(ui, submit, "Search", None, Primary) || ui.input(|i| i.key_pressed(Key::Enter))
    {
        return Action::Search;
    }
    Action::Stay
}

#[test]
fn inserts_whole_combinations_at_the_character_limit() {
    let ctx = Context::default();
    let mut text = "あ".repeat(QUERY_LIMIT - 1);
    assert!(insert(&ctx, &mut text, "きゃ").is_none());
    assert_eq!(text, "あ".repeat(QUERY_LIMIT - 1));
    let mut state = egui::text_edit::TextEditState::default();
    state
        .cursor
        .set_char_range(Some(CCursorRange::two(CCursor::new(1), CCursor::new(2))));
    state.store(&ctx, draft_id());
    assert_eq!(insert(&ctx, &mut text, "きゃ"), Some(1..2));
    assert!(text.starts_with("あきゃあ"));
    assert_eq!(text.chars().count(), QUERY_LIMIT);
}
