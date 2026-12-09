//! `Ctrl+H` acts as backspace on several platforms (e.g. macOS and terminals),
//! so with a selection it must delete the selection like every other delete key.

use egui::{
    Context, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit, pos2,
    text::{CCursor, CCursorRange},
    vec2,
};

struct Output {
    changed: bool,
    cursor: Option<CCursorRange>,
}

fn run(ctx: &Context, id: Id, text: &mut String, events: Vec<Event>) -> Output {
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
            out.changed = ui.add(TextEdit::singleline(text).id(id)).changed();
            out.cursor =
                TextEdit::load_state(ui.ctx(), id).and_then(|state| state.cursor.char_range());
        },
    );
    output.textures_delta.clear(); // no renderer here to consume the font atlas
    out
}

fn focus(ctx: &Context, id: Id, text: &mut String) {
    run(ctx, id, text, vec![]);
    ctx.memory_mut(|mem| mem.request_focus(id));
    run(ctx, id, text, vec![]);
}

fn set_selection(ctx: &Context, id: Id, primary: usize, secondary: usize) {
    let mut state = TextEdit::load_state(ctx, id).expect("the text edit stored its state");
    state.cursor.set_char_range(Some(CCursorRange {
        primary: CCursor::new(primary),
        secondary: CCursor::new(secondary),
        h_pos: None,
    }));
    state.store(ctx, id);
}

fn ctrl_h() -> Event {
    Event::Key {
        key: Key::H,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::CTRL,
    }
}

/// The primary cursor index, for readable assertions.
fn primary(out: &Output) -> Option<usize> {
    out.cursor.map(|range| range.primary.index.0)
}

#[test]
fn ctrl_h_deletes_the_selection() {
    let ctx = Context::default();
    let id = Id::unique("ctrl_h_deletes_selection");
    let mut text = "hello".to_owned();
    focus(&ctx, id, &mut text);

    // Select all: Ctrl+H must delete the whole selection,
    // not the character before the primary cursor:
    set_selection(&ctx, id, 5, 0);
    let out = run(&ctx, id, &mut text, vec![ctrl_h()]);
    assert_eq!(text, "");
    assert!(out.changed);
    assert_eq!(primary(&out), Some(0));

    // A partial selection with the primary cursor at its end:
    text = "hello".to_owned();
    set_selection(&ctx, id, 4, 1);
    let out = run(&ctx, id, &mut text, vec![ctrl_h()]);
    assert_eq!(text, "ho");
    assert!(out.changed);
    assert_eq!(primary(&out), Some(1));

    // A partial selection with the primary cursor at its start:
    text = "hello".to_owned();
    set_selection(&ctx, id, 1, 4);
    let out = run(&ctx, id, &mut text, vec![ctrl_h()]);
    assert_eq!(text, "ho");
    assert!(out.changed);
    assert_eq!(primary(&out), Some(1));

    // Without a selection Ctrl+H still deletes the previous character:
    text = "hello".to_owned();
    set_selection(&ctx, id, 5, 5);
    let out = run(&ctx, id, &mut text, vec![ctrl_h()]);
    assert_eq!(text, "hell");
    assert!(out.changed);
    assert_eq!(primary(&out), Some(4));
}
