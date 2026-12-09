//! Pressing a delete key where there is nothing to delete must not report a change.

use egui::{
    Context, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Show the text edit for one frame, and return whether it reported a change.
fn run(ctx: &Context, id: Id, text: &mut String, cursor_at_end: bool, events: Vec<Event>) -> bool {
    let mut changed = false;
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            ..Default::default()
        },
        |ui| {
            changed = ui
                .add(
                    TextEdit::singleline(text)
                        .id(id)
                        .cursor_at_end(cursor_at_end),
                )
                .changed();
        },
    );
    output.textures_delta.clear(); // no renderer here to consume the font atlas
    changed
}

/// Focus the text edit, with the cursor at the start (or end) of the text.
fn focus(ctx: &Context, id: Id, text: &mut String, cursor_at_end: bool) {
    run(ctx, id, text, cursor_at_end, vec![]);
    ctx.memory_mut(|mem| mem.request_focus(id));
    run(ctx, id, text, cursor_at_end, vec![]);
}

fn set_cursor(ctx: &Context, id: Id, index: usize) {
    let mut state = TextEdit::load_state(ctx, id).expect("the text edit stored its state");
    state
        .cursor
        .set_char_range(Some(CCursorRange::one(CCursor::new(index))));
    state.store(ctx, id);
}

#[test]
fn backspace_at_the_start_is_not_a_change() {
    let ctx = Context::default();
    let id = Id::unique("backspace_at_start");
    let mut text = "abc".to_owned();
    focus(&ctx, id, &mut text, false);

    assert!(!run(&ctx, id, &mut text, false, vec![key(Key::Backspace)]));
    assert_eq!(text, "abc");
}

#[test]
fn delete_at_the_end_is_not_a_change() {
    let ctx = Context::default();
    let id = Id::unique("delete_at_end");
    let mut text = "abc".to_owned();
    focus(&ctx, id, &mut text, true);

    assert!(!run(&ctx, id, &mut text, true, vec![key(Key::Delete)]));
    assert_eq!(text, "abc");
}

#[test]
fn deleting_text_is_still_a_change() {
    let ctx = Context::default();
    let id = Id::unique("backspace_deletes");
    let mut text = "abc".to_owned();
    focus(&ctx, id, &mut text, true);

    assert!(run(&ctx, id, &mut text, true, vec![key(Key::Backspace)]));
    assert_eq!(text, "ab");
}

#[test]
fn deleting_a_newline_is_still_a_change() {
    let ctx = Context::default();
    let id = Id::unique("delete_newline");
    let mut text = "abc\ndef".to_owned();
    focus(&ctx, id, &mut text, true);

    // Just before the newline, where the cursor index stays the same when it is deleted:
    set_cursor(&ctx, id, 3);

    assert!(run(&ctx, id, &mut text, true, vec![key(Key::Delete)]));
    assert_eq!(text, "abcdef");
}
