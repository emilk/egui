//! Regression tests for the lifetime of the [`egui::DragAndDrop`] payload.

use egui::{Context, DragAndDrop, Event, Modifiers, PointerButton, RawInput, Rect, pos2, vec2};

fn run(ctx: &Context, events: Vec<Event>) {
    let output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(100.0, 100.0))),
            events,
            ..Default::default()
        },
        |_ui| {},
    );
    output.drop_without_applying_deltas();
}

fn button(pos: egui::Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Releasing a second pointer button (e.g. right-click while dragging with the
/// left button) must not end an ongoing drag-and-drop operation.
#[test]
fn releasing_a_second_button_does_not_end_the_drag() {
    let ctx = Context::default();
    let pos = pos2(10.0, 10.0);

    // A drag is in progress with the primary button held.
    run(&ctx, vec![button(pos, PointerButton::Primary, true)]);
    DragAndDrop::set_payload(&ctx, "payload");

    // Pressing and releasing another button must not end it:
    run(&ctx, vec![button(pos, PointerButton::Secondary, true)]);
    run(&ctx, vec![button(pos, PointerButton::Secondary, false)]);
    assert!(
        DragAndDrop::has_any_payload(&ctx),
        "releasing an unrelated pointer button ended the drag"
    );

    // Releasing the drag button does end it:
    run(&ctx, vec![button(pos, PointerButton::Primary, false)]);
    assert!(!DragAndDrop::has_any_payload(&ctx));
}
