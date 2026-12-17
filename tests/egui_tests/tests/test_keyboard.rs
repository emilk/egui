//! Tests for how egui tracks and matches keys, using both logical and physical keys.

use egui::{Event, FullKey, Key, KeyCode, KeyEvent, PhysicalKey};
use egui_kittest::Harness;

fn key(logical: Key, physical: KeyCode) -> FullKey {
    FullKey::new(logical, Some(PhysicalKey::Code(physical)))
}

/// Records every key event egui sees, after [`egui::InputState`] has processed it.
fn key_event_recorder() -> Harness<'static, Vec<KeyEvent>> {
    Harness::new_ui_state(
        |ui, events: &mut Vec<KeyEvent>| {
            ui.input(|i| {
                events.extend(i.events.iter().filter_map(|event| match event {
                    Event::Key(key_event) => Some(key_event.clone()),
                    _ => None,
                }));
            });
        },
        Vec::new(),
    )
}

#[test]
fn release_with_different_logical_key_releases_the_pressed_key() {
    let mut harness = key_event_recorder();

    harness.key_down(key(Key::Num1, KeyCode::Digit1));
    harness.run();
    assert!(harness.ctx.input(|i| i.key_down(Key::Num1)));

    // Pressing `Shift` before releasing `1` reports the release as `"!"`.
    harness.key_up(key(Key::Exclamationmark, KeyCode::Digit1));
    harness.run();

    assert!(harness.ctx.input(|i| i.keys_down.is_empty()));
    let released: Vec<_> = harness
        .state()
        .iter()
        .filter(|event| !event.pressed)
        .map(|event| &event.key)
        .collect();
    assert_eq!(
        released,
        [&key(Key::Num1, KeyCode::Digit1)],
        "the release should be reported with the key as it was pressed"
    );
}

#[test]
fn repeat_is_detected_by_physical_key() {
    let mut harness = key_event_recorder();

    harness.key_down(key(Key::Num1, KeyCode::Digit1));
    harness.key_down(key(Key::Exclamationmark, KeyCode::Digit1));
    harness.run();

    let repeats: Vec<_> = harness.state().iter().map(|event| event.repeat).collect();
    assert_eq!(repeats, [false, true]);
}

#[test]
fn keys_with_same_logical_key_are_tracked_separately() {
    let mut harness = key_event_recorder();

    harness.key_down(key(Key::Num1, KeyCode::Digit1));
    harness.key_down(key(Key::Num1, KeyCode::Numpad1));
    harness.key_up(key(Key::Num1, KeyCode::Numpad1));
    harness.run();

    harness.ctx.input(|i| {
        assert!(i.key_down(Key::Num1));
        assert!(i.key_down(PhysicalKey::Code(KeyCode::Digit1)));
        assert!(!i.key_down(PhysicalKey::Code(KeyCode::Numpad1)));
    });
}
