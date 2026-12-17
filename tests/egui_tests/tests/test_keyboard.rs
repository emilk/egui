//! Tests for how egui tracks and matches keys, using both logical and physical keys.

use egui::accesskit::Role;
use egui::os::OperatingSystem;
use egui::{Event, FullKey, Key, KeyCode, KeyEvent, Modifiers, PhysicalKey};
use egui_kittest::{Harness, kittest::Queryable as _};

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

/// A focused single-line [`egui::TextEdit`]; the harness state is its text.
fn focused_text_edit(text: &str) -> Harness<'static, String> {
    let mut harness = Harness::new_ui_state(
        |ui, text: &mut String| {
            ui.add(egui::TextEdit::singleline(text).hint_text("Write something"));
        },
        text.to_owned(),
    );
    harness.get_by_role(Role::TextInput).focus();
    harness.run();
    harness
}

fn type_text(harness: &mut Harness<'static, String>, text: &str) {
    harness.get_by_role(Role::TextInput).type_text(text);
    harness.run();
}

const CMD: Modifiers = Modifiers::COMMAND;

#[test]
fn text_edit_arrow_keys_move_and_select() {
    let mut harness = focused_text_edit("hello");

    // With a selection, a plain arrow key only collapses it.
    harness.key_press_modifiers(CMD, key(Key::A, KeyCode::KeyA));
    harness.key_press(Key::ArrowLeft);
    type_text(&mut harness, "1");
    assert_eq!(harness.state(), "1hello");

    // Without a selection, it moves the cursor.
    harness.key_press(Key::ArrowRight);
    type_text(&mut harness, "2");
    assert_eq!(harness.state(), "1h2ello");

    harness.key_press(Key::ArrowLeft);
    harness.key_press(Key::ArrowLeft);
    type_text(&mut harness, "3");
    assert_eq!(harness.state(), "13h2ello");

    // Shift extends the selection, here over "h2".
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowRight);
    type_text(&mut harness, "4");
    assert_eq!(harness.state(), "134ello");

    // Select "4" backwards, then collapse to the right end of the selection.
    harness.key_press_modifiers(Modifiers::SHIFT, Key::ArrowLeft);
    harness.key_press(Key::ArrowRight);
    type_text(&mut harness, "5");
    assert_eq!(harness.state(), "1345ello");

    // Ctrl moves by word.
    harness.key_press_modifiers(Modifiers::CTRL, Key::ArrowRight);
    type_text(&mut harness, "6");
    assert_eq!(harness.state(), "1345ello6");
}

#[test]
fn text_edit_mac_ctrl_shortcuts_move_without_selecting() {
    let mut harness = focused_text_edit("hello");
    harness.ctx.set_os(OperatingSystem::Mac);

    harness.key_press_modifiers(CMD, key(Key::A, KeyCode::KeyA));
    harness.key_press(Key::ArrowRight);

    // `Ctrl+A` moves to the start of the row.
    harness.key_press_modifiers(Modifiers::CTRL, key(Key::A, KeyCode::KeyA));
    type_text(&mut harness, "1");
    assert_eq!(harness.state(), "1hello");

    // `Ctrl+E` moves to the end of the row.
    harness.key_press_modifiers(Modifiers::CTRL, key(Key::E, KeyCode::KeyE));
    type_text(&mut harness, "2");
    assert_eq!(harness.state(), "1hello2");
}
