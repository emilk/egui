//! Tests for how egui tracks and matches keys, using both logical and physical keys.

use egui::accesskit::Role;
use egui::os::OperatingSystem;
use egui::{
    Event, FullKey, Key, KeyCode, KeyEvent, KeyLocation, KeyboardShortcut, Modifiers, NamedKey,
    PhysicalKey, ShortcutKey,
};
use egui_kittest::{Harness, kittest::Queryable as _};

fn key(logical: &'static str, physical: KeyCode) -> FullKey {
    FullKey::new(Key::character(logical), Some(PhysicalKey::Code(physical)))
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

    harness.key_down(key("a", KeyCode::KeyA));
    harness.run();
    assert!(harness.ctx.input(|i| i.key_down(Key::character("a"))));

    // Pressing `Shift` before releasing `a` reports the release as `"A"`.
    harness.key_up(key("A", KeyCode::KeyA));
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
        [&key("a", KeyCode::KeyA)],
        "the release should be reported with the key as it was pressed"
    );
}

#[test]
fn release_without_physical_key_ignores_letter_case() {
    let mut harness = key_event_recorder();

    // E.g. a virtual keyboard on the web, which reports no physical key.
    harness.key_down(Key::character("a"));
    harness.key_up(Key::character("A"));
    harness.run();

    assert!(harness.ctx.input(|i| i.keys_down.is_empty()));
}

#[test]
fn repeat_is_detected_by_physical_key() {
    let mut harness = key_event_recorder();

    harness.key_down(key("a", KeyCode::KeyA));
    harness.key_down(key("A", KeyCode::KeyA));
    harness.run();

    let repeats: Vec<_> = harness.state().iter().map(|event| event.repeat).collect();
    assert_eq!(repeats, [false, true]);
}

#[test]
fn keys_with_same_logical_key_are_tracked_separately() {
    let mut harness = key_event_recorder();

    harness.key_down(key("1", KeyCode::Digit1));
    harness.key_down(key("1", KeyCode::Numpad1));
    harness.key_up(key("1", KeyCode::Numpad1));
    harness.run();

    harness.ctx.input(|i| {
        assert!(i.key_down(Key::character("1")));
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

#[test]
fn text_edit_select_all_on_non_latin_layout() {
    let mut harness = focused_text_edit("hello");

    // `Cmd+A` on a Russian layout: the `KeyA` key produces "ф".
    harness.key_press_modifiers(Modifiers::COMMAND, key("ф", KeyCode::KeyA));
    harness.get_by_role(Role::TextInput).type_text("x");
    harness.run();

    assert_eq!(harness.state(), "x");
}

const CMD: Modifiers = Modifiers::COMMAND;
const CMD_SHIFT: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// Does pressing `key` while holding `pressed_modifiers` trigger the given shortcut?
fn triggers(
    pressed_modifiers: Modifiers,
    key: &FullKey,
    shortcut_modifiers: Modifiers,
    shortcut_key: &str,
) -> bool {
    let shortcut = KeyboardShortcut::new(
        shortcut_modifiers,
        ShortcutKey::new(Key::Character(shortcut_key.into())),
    );
    let mut harness = Harness::new_ui_state(
        |ui, triggered: &mut bool| *triggered |= ui.input_mut(|i| i.consume_shortcut(&shortcut)),
        false,
    );
    harness.key_press_modifiers(pressed_modifiers, key.clone());
    harness.run();
    *harness.state()
}

#[test]
fn shortcut_can_name_the_key_with_or_without_shift() {
    // US layout: `Shift+=` types `+`.
    let plus = key("+", KeyCode::Equal).with_unmodified(Key::character("="));
    assert!(triggers(CMD_SHIFT, &plus, CMD, "+"));
    assert!(triggers(CMD_SHIFT, &plus, CMD_SHIFT, "="));
    assert!(
        !triggers(CMD_SHIFT, &plus, CMD, "="),
        "Shift was needed to type `+`, so this is not `Cmd+=`"
    );

    // Japanese layout: `Shift+-` types `=`, so `Cmd+=` must not also be `Cmd+-`.
    let equals = key("=", KeyCode::Minus).with_unmodified(Key::character("-"));
    assert!(triggers(CMD_SHIFT, &equals, CMD, "="));
    assert!(!triggers(CMD_SHIFT, &equals, CMD, "-"));

    // Shift only changes the case of letters, so it is still ignored for them.
    let s = key("s", KeyCode::KeyS).with_unmodified(Key::character("s"));
    assert!(triggers(CMD_SHIFT, &s, CMD, "s"));
    assert!(triggers(CMD_SHIFT, &s, CMD_SHIFT, "s"));
}

#[test]
fn shortcut_can_name_the_us_layout_key_in_the_same_position() {
    // AZERTY: the `1` key types `&` without Shift.
    let ampersand = key("&", KeyCode::Digit1).with_unmodified(Key::character("&"));
    assert!(triggers(CMD, &ampersand, CMD, "1"));
    assert!(triggers(CMD, &ampersand, CMD, "&"));
    let one = key("1", KeyCode::Digit1).with_unmodified(Key::character("&"));
    assert!(triggers(CMD_SHIFT, &one, CMD, "1"));

    // US International: the `` ` `` key is a dead key.
    let dead = FullKey::new(
        NamedKey::Dead.into(),
        Some(PhysicalKey::Code(KeyCode::Backquote)),
    );
    assert!(triggers(CMD, &dead, CMD, "`"));

    // German: a shortcut can name `ö` itself, or the US key in its position.
    let o_umlaut = key("ö", KeyCode::Semicolon).with_unmodified(Key::character("ö"));
    assert!(triggers(CMD, &o_umlaut, CMD, "ö"));
    assert!(triggers(CMD, &o_umlaut, CMD, ";"));
}

/// Web and mobile do not report the unmodified key, but shortcuts should work as on desktop.
#[test]
fn shortcuts_work_without_an_unmodified_key() {
    // US layout: `Shift+=` types `+`.
    let plus = key("+", KeyCode::Equal);
    assert!(triggers(CMD_SHIFT, &plus, CMD, "+"));
    assert!(triggers(CMD_SHIFT, &plus, CMD_SHIFT, "="));
    assert!(!triggers(CMD_SHIFT, &plus, CMD, "="));

    // US layout: `Shift+1` types `!`.
    let exclamation = key("!", KeyCode::Digit1);
    assert!(triggers(CMD_SHIFT, &exclamation, CMD, "!"));
    assert!(triggers(CMD_SHIFT, &exclamation, CMD_SHIFT, "1"));
    assert!(
        !triggers(CMD_SHIFT, &exclamation, CMD, "1"),
        "Shift was needed to type `!`, so this is not `Cmd+1`"
    );

    // AZERTY: `Shift+1` types `1`, which is what the US layout has there without Shift.
    let one = key("1", KeyCode::Digit1);
    assert!(triggers(CMD_SHIFT, &one, CMD, "1"));

    // Russian layout: Shift only changes the case of letters, so it is still ignored for them.
    let ya = key("Я", KeyCode::KeyZ);
    assert!(triggers(CMD_SHIFT, &ya, CMD, "z"));
    assert!(triggers(CMD_SHIFT, &ya, CMD_SHIFT, "z"));
}

#[test]
fn numpad_shortcuts_follow_num_lock() {
    // With Num Lock on, some platforms report `End` as the unmodified key of numpad `1`.
    let numpad_1 = key("1", KeyCode::Numpad1)
        .with_unmodified(NamedKey::End.into())
        .with_location(KeyLocation::Numpad);
    assert!(triggers(CMD, &numpad_1, CMD, "1"));
    assert_eq!(numpad_1.shortcut_key(), ShortcutKey::simple("1"));
    assert!(!numpad_1.matches_shortcut_key(&ShortcutKey::named(NamedKey::End)));

    // With Num Lock off, the same key is `End`.
    let numpad_end = FullKey::new(
        NamedKey::End.into(),
        Some(PhysicalKey::Code(KeyCode::Numpad1)),
    )
    .with_unmodified(NamedKey::End.into())
    .with_location(KeyLocation::Numpad);
    assert!(numpad_end.matches_shortcut_key(&ShortcutKey::named(NamedKey::End)));
    assert!(!triggers(CMD, &numpad_end, CMD, "1"));
}

#[test]
fn matches_shortcut_rejects_extra_modifiers() {
    fn pressed(modifiers: Modifiers, key: FullKey) -> KeyEvent {
        KeyEvent {
            key,
            pressed: true,
            repeat: false,
            modifiers,
        }
    }

    fn shortcut(modifiers: Modifiers, key: &str) -> KeyboardShortcut {
        KeyboardShortcut::new(modifiers, ShortcutKey::new(Key::Character(key.into())))
    }

    let s = key("S", KeyCode::KeyS).with_unmodified(Key::character("s"));
    let cmd_shift_s = pressed(CMD_SHIFT, s.clone());
    assert!(cmd_shift_s.matches_shortcut(&shortcut(CMD_SHIFT, "s")));
    assert!(!cmd_shift_s.matches_shortcut(&shortcut(CMD, "s")));
    assert!(cmd_shift_s.matches_shortcut_logically(&shortcut(CMD, "s")));

    let cmd_alt_s = pressed(CMD | Modifiers::ALT, s.clone());
    assert!(!cmd_alt_s.matches_shortcut(&shortcut(CMD, "s")));
    assert!(cmd_alt_s.matches_shortcut_logically(&shortcut(CMD, "s")));

    assert!(!pressed(CMD, s).matches_shortcut(&shortcut(CMD_SHIFT, "s")));

    // Hebrew layout: Shift turns `ש` into `A`. For a letter, that is still an extra modifier.
    let a = key("A", KeyCode::KeyA).with_unmodified(Key::character("ש"));
    let cmd_shift_a = pressed(CMD_SHIFT, a);
    assert!(cmd_shift_a.matches_shortcut(&shortcut(CMD_SHIFT, "a")));
    assert!(!cmd_shift_a.matches_shortcut(&shortcut(CMD, "a")));
    assert!(cmd_shift_a.matches_shortcut_logically(&shortcut(CMD, "a")));

    // US layout: Shift is needed to type `+`, so it is not an extra modifier for `Cmd` + `"+"`.
    let plus = key("+", KeyCode::Equal).with_unmodified(Key::character("="));
    let cmd_plus = pressed(CMD_SHIFT, plus);
    assert!(cmd_plus.matches_shortcut(&shortcut(CMD, "+")));
    assert!(cmd_plus.matches_shortcut(&shortcut(CMD_SHIFT, "=")));
    assert!(!cmd_plus.matches_shortcut(&shortcut(CMD, "=")));

    // The same without an unmodified key (web, mobile).
    let cmd_plus = pressed(CMD_SHIFT, key("+", KeyCode::Equal));
    assert!(cmd_plus.matches_shortcut(&shortcut(CMD, "+")));
    assert!(cmd_plus.matches_shortcut(&shortcut(CMD_SHIFT, "=")));
    assert!(!cmd_plus.matches_shortcut(&shortcut(CMD, "=")));

    let arrow_left = KeyboardShortcut::new(Modifiers::NONE, NamedKey::ArrowLeft.into());
    assert!(pressed(Modifiers::NONE, NamedKey::ArrowLeft.into()).matches_shortcut(&arrow_left));
    assert!(!pressed(Modifiers::SHIFT, NamedKey::ArrowLeft.into()).matches_shortcut(&arrow_left));
    assert!(!pressed(Modifiers::ALT, NamedKey::ArrowLeft.into()).matches_shortcut(&arrow_left));
}

#[test]
fn logical_keys_are_case_sensitive_but_shortcut_keys_are_not() {
    let mut harness = key_event_recorder();

    // `Shift+A`, or `A` with Caps Lock on.
    harness.key_down(key("A", KeyCode::KeyA));
    harness.run();

    harness.ctx.input(|i| {
        assert!(!i.key_down(Key::character("a")));
        assert!(i.key_down(Key::character("A")));
        assert!(i.key_down(ShortcutKey::simple("a")));
        assert!(i.key_down(PhysicalKey::Code(KeyCode::KeyA)));
    });
}

#[test]
fn text_edit_arrow_keys_move_and_select() {
    let mut harness = focused_text_edit("hello");

    // With a selection, a plain arrow key only collapses it.
    harness.key_press_modifiers(CMD, key("a", KeyCode::KeyA));
    harness.key_press(NamedKey::ArrowLeft);
    type_text(&mut harness, "1");
    assert_eq!(harness.state(), "1hello");

    // Without a selection, it moves the cursor.
    harness.key_press(NamedKey::ArrowRight);
    type_text(&mut harness, "2");
    assert_eq!(harness.state(), "1h2ello");

    harness.key_press(NamedKey::ArrowLeft);
    harness.key_press(NamedKey::ArrowLeft);
    type_text(&mut harness, "3");
    assert_eq!(harness.state(), "13h2ello");

    // Shift extends the selection, here over "h2".
    harness.key_press_modifiers(Modifiers::SHIFT, NamedKey::ArrowRight);
    harness.key_press_modifiers(Modifiers::SHIFT, NamedKey::ArrowRight);
    type_text(&mut harness, "4");
    assert_eq!(harness.state(), "134ello");

    // Select "4" backwards, then collapse to the right end of the selection.
    harness.key_press_modifiers(Modifiers::SHIFT, NamedKey::ArrowLeft);
    harness.key_press(NamedKey::ArrowRight);
    type_text(&mut harness, "5");
    assert_eq!(harness.state(), "1345ello");

    // Ctrl moves by word.
    harness.key_press_modifiers(Modifiers::CTRL, NamedKey::ArrowRight);
    type_text(&mut harness, "6");
    assert_eq!(harness.state(), "1345ello6");
}

#[test]
fn text_edit_mac_ctrl_shortcuts_move_without_selecting() {
    let mut harness = focused_text_edit("hello");
    harness.ctx.set_os(OperatingSystem::Mac);

    harness.key_press_modifiers(CMD, key("a", KeyCode::KeyA));
    harness.key_press(NamedKey::ArrowRight);

    // `Ctrl+A` moves to the start of the row.
    harness.key_press_modifiers(Modifiers::CTRL, key("a", KeyCode::KeyA));
    type_text(&mut harness, "1");
    assert_eq!(harness.state(), "1hello");

    // `Ctrl+E` moves to the end of the row.
    harness.key_press_modifiers(Modifiers::CTRL, key("e", KeyCode::KeyE));
    type_text(&mut harness, "2");
    assert_eq!(harness.state(), "1hello2");
}
