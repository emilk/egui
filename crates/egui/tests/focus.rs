//! Regression tests for keyboard focus.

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

/// Run one pass with three buttons, returning their ids and the ids that saw `gained_focus`.
fn run(ctx: &Context, events: Vec<Event>) -> (Vec<Id>, Vec<Id>) {
    let mut ids = Vec::new();
    let mut gained_focus = Vec::new();
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            ..Default::default()
        },
        |ui| {
            for label in ["a", "b", "c"] {
                let response = ui.add(Button::new(label));
                if response.gained_focus() {
                    gained_focus.push(response.id);
                }
                ids.push(response.id);
            }
        },
    );
    output.textures_delta.clear();
    (ids, gained_focus)
}

/// Focus the last widget when Shift+Tab is pressed on the very first frame.
///
/// The last widget of the frame is only known at the end of the pass, so the focus is
/// applied in the next pass - where the widget also sees `gained_focus`.
/// <https://github.com/emilk/egui/issues/1248>
#[test]
fn shift_tab_focuses_last_widget_on_first_frame() {
    let ctx = Context::default();

    let (ids, gained_focus) = run(&ctx, vec![key(Key::Tab, Modifiers::SHIFT)]);
    assert!(
        ctx.memory(|mem| mem.focused()).is_none(),
        "The last widget is only known at the end of the pass"
    );
    assert!(gained_focus.is_empty());

    let (ids_again, gained_focus) = run(&ctx, vec![]);
    assert_eq!(ids, ids_again);
    assert_eq!(
        ctx.memory(|mem| mem.focused()),
        Some(ids[2]),
        "Shift+Tab on the first frame should focus the last widget"
    );
    assert_eq!(
        gained_focus,
        vec![ids[2]],
        "The widget focused by Shift+Tab should see `gained_focus`"
    );
}

/// Shift+Tab from the first widget wraps around to the last one.
#[test]
fn shift_tab_wraps_from_first_widget() {
    let ctx = Context::default();

    // Focus the first widget:
    let (ids, _) = run(&ctx, vec![key(Key::Tab, Modifiers::NONE)]);
    assert_eq!(ctx.memory(|mem| mem.focused()), Some(ids[0]));

    // Shift+Tab from there wraps to the last widget, one pass later:
    run(&ctx, vec![key(Key::Tab, Modifiers::SHIFT)]);
    run(&ctx, vec![]);
    assert_eq!(ctx.memory(|mem| mem.focused()), Some(ids[2]));
}
