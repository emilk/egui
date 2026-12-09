//! Regression tests for keyboard focus navigation.

use egui::{Button, Context, Event, Id, Key, Modifiers, RawInput, Rect, pos2, vec2};

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Run one pass with three buttons, returning their ids in focus order.
fn run(ctx: &Context, events: Vec<Event>) -> Vec<Id> {
    let mut ids = Vec::new();
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            ..Default::default()
        },
        |ui| {
            for label in ["a", "b", "c"] {
                ids.push(ui.add(Button::new(label)).id);
            }
        },
    );
    output.textures_delta.clear();
    ids
}

/// Tab pressed in the pass after Shift+Tab should return to the widget we came from,
/// not skip it.
///
/// Shift+Tab moves the focus with a one-pass delay (`widget_next_frame`), so at the
/// start of the next pass the previously focused widget is still `id_previous_frame`.
/// Tab must not treat that widget as already visited.
#[test]
fn tab_after_shift_tab_returns_to_the_previously_focused_widget() {
    let ctx = Context::default();

    // Move the focus to the middle button:
    run(&ctx, vec![key(Key::Tab, Modifiers::NONE)]); // -> a
    let ids = run(&ctx, vec![key(Key::Tab, Modifiers::NONE)]); // -> b
    assert_eq!(ctx.memory(|mem| mem.focused()), Some(ids[1]));

    // Shift+Tab moves the focus to `a` at the start of the next pass:
    run(&ctx, vec![key(Key::Tab, Modifiers::SHIFT)]);
    run(&ctx, vec![key(Key::Tab, Modifiers::NONE)]);

    assert_eq!(
        ctx.memory(|mem| mem.focused()),
        Some(ids[1]),
        "Tab after Shift+Tab should return to the previously focused widget"
    );
}
