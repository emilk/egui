use core::num::NonZeroUsize;

use egui::{Context, Event, Id, Key, Modifiers, Pos2, RawInput, Rect, TextEdit, vec2};

fn input_with(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
        events,
        ..Default::default()
    }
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

/// A widget that is given focus before it is shown must lock the arrow keys in
/// that same pass, or the first arrow key press moves focus to another widget.
#[test]
fn arrow_key_after_focus_requested_before_showing_moves_caret_not_focus() {
    let ctx = Context::default();
    // Keep it single-pass so no second pass can apply the focus lock filter.
    ctx.options_mut(|options| options.max_passes = NonZeroUsize::new(1).unwrap());
    let mut text = String::new();
    let edit_id = Id::unique("editor");

    // Frame 1: request focus for the editor before showing it.
    let output = ctx.run_ui(input_with(vec![]), |ui| {
        ui.memory_mut(|mem| mem.request_focus(edit_id));
        ui.horizontal(|ui| {
            let _ = ui.button("before");
            ui.add(
                TextEdit::singleline(&mut text)
                    .id(edit_id)
                    .desired_width(60.0),
            );
            let _ = ui.button("after");
        });
    });
    output.drop_without_applying_deltas();
    assert_eq!(ctx.memory(|m| m.focused()), Some(edit_id));

    // Frame 2: the right arrow key must move the caret, not the focus.
    let output = ctx.run_ui(input_with(vec![key(Key::ArrowRight)]), |ui| {
        ui.horizontal(|ui| {
            let _ = ui.button("before");
            ui.add(
                TextEdit::singleline(&mut text)
                    .id(edit_id)
                    .desired_width(60.0),
            );
            let _ = ui.button("after");
        });
    });
    output.drop_without_applying_deltas();
    assert_eq!(
        ctx.memory(|m| m.focused()),
        Some(edit_id),
        "ArrowRight must not move focus away from the text edit"
    );
}
