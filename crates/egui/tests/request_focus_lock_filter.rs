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

/// Re-requesting focus for a widget that already has it must keep its focus-lock
/// filter, or the first arrow key after a click or drag moves focus to another widget.
#[test]
fn arrow_key_after_re_requested_focus_moves_caret_not_focus() {
    let ctx = Context::default();
    // Keep it single-pass so no second pass can apply the focus lock filter.
    ctx.options_mut(|options| options.max_passes = NonZeroUsize::new(1).unwrap());
    let mut text = String::from("hello");
    let edit_id = Id::unique("editor");

    let show = |ctx: &Context, text: &mut String, request_focus: bool| {
        let output = ctx.run_ui(input_with(vec![]), |ui| {
            ui.horizontal(|ui| {
                let _ = ui.button("before");
                let _ = ui.add(TextEdit::singleline(text).id(edit_id).desired_width(60.0));
                let _ = ui.button("after");
                if request_focus {
                    ui.memory_mut(|mem| mem.request_focus(edit_id));
                }
            });
        });
        output.drop_without_applying_deltas();
    };

    // Frame 1: focus the editor at the end of the frame, like a click does.
    show(&ctx, &mut text, true);
    assert_eq!(ctx.memory(|m| m.focused()), Some(edit_id));

    // Frame 2: the editor has focus and locks the arrow keys, then focus is requested
    // again, like dragging inside the editor does every frame.
    show(&ctx, &mut text, true);

    // Frame 3: the arrow key must move the caret, not the focus.
    let output = ctx.run_ui(input_with(vec![key(Key::ArrowRight)]), |ui| {
        ui.horizontal(|ui| {
            let _ = ui.button("before");
            let _ = ui.add(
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
