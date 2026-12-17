//! A [`TextEdit`] over an immutable buffer is read-only: editing keys must neither
//! report a change nor move the cursor.

use egui::{
    Context, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};

struct Output {
    changed: bool,
    cursor: Option<CCursorRange>,
}

fn run(ctx: &Context, id: Id, text: &mut &str, events: Vec<Event>) -> Output {
    let mut out = Output {
        changed: false,
        cursor: None,
    };
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            ..Default::default()
        },
        |ui| {
            let response = ui.add(TextEdit::multiline(text).id(id));
            out.changed = response.changed();
            out.cursor =
                TextEdit::load_state(ui.ctx(), id).and_then(|state| state.cursor.char_range());
        },
    );
    output.textures_delta.clear(); // no renderer here to consume the font atlas
    out
}

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn editing_keys_do_nothing_in_a_read_only_text_edit() {
    let ctx = Context::default();
    let id = Id::unique("read_only_text_edit");
    let mut text = "hello";

    run(&ctx, id, &mut text, vec![]);
    ctx.memory_mut(|mem| mem.request_focus(id));

    // The cursor starts at the end of the text (the default).
    let before = run(&ctx, id, &mut text, vec![]);
    assert_eq!(before.cursor, Some(CCursorRange::one(CCursor::new(5))));

    // Backspace has nothing to delete, so it must not move the cursor:
    let after_backspace = run(&ctx, id, &mut text, vec![key(Key::Backspace)]);
    assert!(!after_backspace.changed);
    assert_eq!(
        after_backspace.cursor,
        Some(CCursorRange::one(CCursor::new(5)))
    );

    // Typing cannot change an immutable buffer, so it must not report a change:
    let after_text = run(&ctx, id, &mut text, vec![Event::Text("a".to_owned())]);
    assert!(!after_text.changed);

    assert_eq!(text, "hello");
}
