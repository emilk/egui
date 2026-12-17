use egui::{Context, Event, Id, Key, Modifiers, Pos2, RawInput, Rect, TextEdit, vec2};

fn raw_input(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
        events,
        focused: true,
        ..Default::default()
    }
}

fn show(ctx: &Context, text: &mut String, id: Id, events: Vec<Event>) {
    let output = ctx.run_ui(raw_input(events), |ui| {
        ui.add(TextEdit::singleline(text).id(id).desired_width(100.0));
        let _ = ui.button("other");
    });
    output.drop_without_applying_deltas();
}

fn arrow_down() -> Event {
    Event::Key {
        key: Key::ArrowDown,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

/// A focus request can arrive after the widget ran for this pass, e.g. from
/// `Response::request_focus` called after `ui.add`. The widget only installs its
/// focus-lock event filter on the next pass, after `Memory` already saw the arrow
/// key. The arrow key must still go to the widget instead of moving focus to the
/// next widget.
#[test]
fn arrow_key_after_late_focus_request_does_not_move_focus() {
    let ctx = Context::default();
    let id = Id::unique("editor");
    let mut text = String::new();

    // First pass: let the widget lay out.
    show(&ctx, &mut text, id, vec![]);

    // Focus is requested after the widget was shown.
    let output = ctx.run_ui(raw_input(vec![]), |ui| {
        ui.add(TextEdit::singleline(&mut text).id(id).desired_width(100.0));
        ui.memory_mut(|memory| memory.request_focus(id));
    });
    output.drop_without_applying_deltas();
    assert_eq!(ctx.memory(|memory| memory.focused()), Some(id));

    // The next arrow key must not move focus to the button below.
    show(&ctx, &mut text, id, vec![arrow_down()]);
    assert_eq!(
        ctx.memory(|memory| memory.focused()),
        Some(id),
        "ArrowDown moved focus away from the text edit"
    );
}
