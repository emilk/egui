//! A disabled [`TextEdit`] must not be editable, even if it still has focus.

use egui::{Context, Event, Id, Key, Modifiers, RawInput, Rect, TextEdit, accesskit, pos2, vec2};

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// Show the text edit for one pass, enabled or disabled.
fn pass(ctx: &Context, id: Id, text: &mut String, enabled: bool, events: Vec<Event>) {
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            focused: true,
            events,
            ..Default::default()
        },
        |ui| {
            ui.add_enabled(enabled, TextEdit::singleline(text).id(id));
        },
    );
    output.textures_delta.clear(); // No renderer here to consume the font atlas.
}

#[test]
fn a_disabled_text_edit_is_not_editable() {
    let ctx = Context::default();
    let id = Id::unique("disabled_text_edit");
    let mut text = "abc".to_owned();

    // Focus the field while it is enabled:
    pass(&ctx, id, &mut text, true, vec![]);
    ctx.memory_mut(|mem| mem.request_focus(id));
    pass(&ctx, id, &mut text, true, vec![]);

    // Focus is released when a widget is disabled, but only after it has run,
    // so the pass in which it is disabled must already ignore input:
    pass(
        &ctx,
        id,
        &mut text,
        false,
        vec![Event::Text("x".to_owned())],
    );
    assert_eq!(text, "abc", "a disabled text edit must not accept text");

    pass(&ctx, id, &mut text, false, vec![key(Key::Backspace)]);
    assert_eq!(text, "abc", "a disabled text edit must not accept keys");

    // Assistive technologies can set the value without focusing the widget:
    let request = accesskit::ActionRequest {
        action: accesskit::Action::SetValue,
        target_node: id.accesskit_id(),
        target_tree: accesskit::TreeId::ROOT,
        data: Some(accesskit::ActionData::Value("zzz".into())),
    };
    pass(
        &ctx,
        id,
        &mut text,
        false,
        vec![Event::AccessKitActionRequest(request)],
    );
    assert_eq!(
        text, "abc",
        "a disabled text edit must not accept a value from assistive technology"
    );

    // Re-enabled, it is editable again:
    pass(&ctx, id, &mut text, true, vec![]);
    ctx.memory_mut(|mem| mem.request_focus(id));
    pass(&ctx, id, &mut text, true, vec![Event::Text("y".to_owned())]);
    assert_eq!(text, "abcy");
}
