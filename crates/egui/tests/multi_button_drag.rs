//! Multi-button pointer gestures: pressing and releasing a second button
//! must not cancel a click or drag that is already in progress.
//!
//! See <https://github.com/emilk/egui/issues/2613>.

use egui::{Context, Event, Id, Modifiers, PointerButton, RawInput, Rect, Sense, pos2, vec2};

fn button_event(pos: egui::Pos2, button: PointerButton, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[derive(Debug, Default)]
struct Seen {
    clicked: bool,
    dragged: bool,
    drag_started: bool,
    drag_stopped: bool,
}

/// Runs one frame with a widget that senses both clicks and drags.
fn frame(ctx: &Context, time: f64, events: Vec<Event>) -> Seen {
    let mut seen = Seen::default();
    let output = ctx.run_ui(
        RawInput {
            time: Some(time),
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            ..Default::default()
        },
        |ui| {
            let response = ui.interact(
                Rect::from_min_size(pos2(10.0, 10.0), vec2(200.0, 200.0)),
                Id::unique("multi_button_widget"),
                Sense::click_and_drag(),
            );
            seen = Seen {
                clicked: response.clicked(),
                dragged: response.dragged(),
                drag_started: response.drag_started(),
                drag_stopped: response.drag_stopped(),
            };
        },
    );
    output.drop_without_applying_deltas();
    seen
}

#[test]
fn releasing_another_button_does_not_cancel_drag() {
    let ctx = Context::default();
    let start = pos2(50.0, 50.0);
    let dragged_to = pos2(150.0, 50.0);

    // First frame only registers the widget for hit-testing.
    frame(&ctx, -0.1, vec![]);

    frame(
        &ctx,
        0.0,
        vec![
            Event::PointerMoved(start),
            button_event(start, PointerButton::Primary, true),
        ],
    );
    let seen = frame(&ctx, 0.1, vec![Event::PointerMoved(dragged_to)]);
    assert!(seen.dragged);
    assert!(seen.drag_started);

    // Press and release a second button while the first one is still held:
    let seen = frame(
        &ctx,
        0.2,
        vec![button_event(dragged_to, PointerButton::Secondary, true)],
    );
    assert!(
        seen.dragged,
        "pressing a second button must not cancel the drag"
    );

    let seen = frame(
        &ctx,
        0.3,
        vec![button_event(dragged_to, PointerButton::Secondary, false)],
    );
    assert!(
        seen.dragged,
        "releasing a second button must not cancel the drag"
    );
    assert!(!seen.drag_stopped);

    // …and the drag continues:
    let seen = frame(&ctx, 0.4, vec![Event::PointerMoved(pos2(160.0, 50.0))]);
    assert!(seen.dragged);

    // Releasing the button that started the drag ends it:
    let seen = frame(
        &ctx,
        0.5,
        vec![button_event(
            pos2(160.0, 50.0),
            PointerButton::Primary,
            false,
        )],
    );
    assert!(!seen.dragged);
    assert!(seen.drag_stopped);
}

#[test]
fn releasing_another_button_does_not_cancel_click() {
    let ctx = Context::default();
    let pos = pos2(50.0, 50.0);

    frame(&ctx, -0.1, vec![]);

    frame(
        &ctx,
        0.0,
        vec![
            Event::PointerMoved(pos),
            button_event(pos, PointerButton::Primary, true),
        ],
    );
    frame(
        &ctx,
        0.1,
        vec![button_event(pos, PointerButton::Secondary, true)],
    );
    frame(
        &ctx,
        0.2,
        vec![button_event(pos, PointerButton::Secondary, false)],
    );

    let seen = frame(
        &ctx,
        0.3,
        vec![button_event(pos, PointerButton::Primary, false)],
    );
    assert!(
        seen.clicked,
        "the primary click must not be swallowed by the secondary button"
    );
}
