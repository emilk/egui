//! Tab only indents when it is not part of a modifier shortcut.
//!
//! `Alt+Tab`, `Ctrl+Tab` and `Cmd+Tab` belong to the window manager or the
//! application, not to the text field, so a focused code editor must not
//! insert a tab for them.

use egui::{Context, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit, pos2, vec2};

fn key_event(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Runs one frame and returns whether the text edit reported a change.
fn run(ctx: &Context, id: Id, text: &mut String, events: Vec<Event>) -> bool {
    let mut changed = false;
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            ..Default::default()
        },
        |ui| {
            let response = ui.add(TextEdit::multiline(text).lock_focus(true).id(id));
            changed = response.changed();
        },
    );
    output.textures_delta.clear(); // no renderer to consume the font atlas
    changed
}

#[test]
fn tab_with_a_command_modifier_does_not_indent() {
    let ctx = Context::default();
    let id = Id::unique("tab_modifier_shortcuts");
    let mut text = String::new();

    // First frame allocates the widget; then give it focus.
    run(&ctx, id, &mut text, vec![]);
    ctx.memory_mut(|mem| mem.request_focus(id));

    for modifiers in [Modifiers::ALT, Modifiers::CTRL, Modifiers::COMMAND] {
        let changed = run(&ctx, id, &mut text, vec![key_event(Key::Tab, modifiers)]);
        assert_eq!(text, "", "Tab with {modifiers:?} must not insert text");
        assert!(!changed, "Tab with {modifiers:?} must not report a change");
    }

    // Plain Tab still indents, and Shift+Tab still outdents:
    assert!(run(
        &ctx,
        id,
        &mut text,
        vec![key_event(Key::Tab, Modifiers::NONE)]
    ));
    assert_eq!(text, "\t");
    assert!(run(
        &ctx,
        id,
        &mut text,
        vec![key_event(Key::Tab, Modifiers::SHIFT)]
    ));
    assert_eq!(text, "");
}
