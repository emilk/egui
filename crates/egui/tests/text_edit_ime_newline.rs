//! An IME commit of a newline must end the composition.
//!
//! A newline is inserted by `Key::Enter`, not by the IME commit, but the commit still
//! ends the composition: the pre-edit text must be cleared instead of being left in the
//! buffer as if it had been committed.

use egui::{Context, Event, Id, ImeEvent, RawInput, Rect, TextEdit, pos2, vec2};

fn pass(ctx: &Context, id: Id, multiline: bool, text: &mut String, events: Vec<Event>) {
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            focused: true,
            ..Default::default()
        },
        |ui| {
            let edit = if multiline {
                TextEdit::multiline(text)
            } else {
                TextEdit::singleline(text)
            };
            ui.add(edit.id(id));
        },
    );
    output.textures_delta.clear(); // no renderer here to consume the font atlas
}

fn preedit(text: &str) -> Event {
    Event::Ime(ImeEvent::Preedit {
        text: text.to_owned(),
        active_range_chars: None,
    })
}

fn commit(text: &str) -> Event {
    Event::Ime(ImeEvent::Commit(text.to_owned()))
}

/// Create a focused [`TextEdit`] with the given starting text.
fn focused_edit(multiline: bool, start: &str) -> (Context, Id, String) {
    let ctx = Context::default();
    let id = Id::unique("ime_newline_commit");
    let mut text = start.to_owned();
    pass(&ctx, id, multiline, &mut text, vec![]);
    ctx.memory_mut(|mem| mem.request_focus(id));
    pass(&ctx, id, multiline, &mut text, vec![]);
    (ctx, id, text)
}

fn cursor(ctx: &Context, id: Id) -> Option<egui::text::CCursorRange> {
    let state = TextEdit::load_state(ctx, id)?;
    state.cursor.char_range()
}

#[test]
fn a_newline_commit_ends_the_composition() {
    let (ctx, id, mut text) = focused_edit(true, "ab");

    pass(&ctx, id, true, &mut text, vec![preedit("に")]);
    assert_eq!(
        text, "abに",
        "the pre-edit text is inserted while composing"
    );

    pass(&ctx, id, true, &mut text, vec![commit("\n")]);
    assert_eq!(
        text, "ab",
        "a newline commit must not leave the pre-edit text behind"
    );
    assert_eq!(
        cursor(&ctx, id),
        Some(egui::text::CCursorRange::one(egui::text::CCursor::new(2))),
        "the cursor ends up where the composition started"
    );

    // The composition is over, so the next pre-edit starts fresh at the cursor:
    pass(&ctx, id, true, &mut text, vec![preedit("ほ")]);
    pass(&ctx, id, true, &mut text, vec![commit("ほ")]);
    assert_eq!(text, "abほ");
}

#[test]
fn a_newline_commit_in_a_singleline_edit_ends_the_composition() {
    let (ctx, id, mut text) = focused_edit(false, "ab");
    pass(&ctx, id, false, &mut text, vec![preedit("に")]);
    assert_eq!(text, "abに");
    pass(&ctx, id, false, &mut text, vec![commit("\n")]);
    assert_eq!(text, "ab");
}
