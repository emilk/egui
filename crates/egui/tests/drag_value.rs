use egui::{Context, DragValue, Event, Key, Modifiers, RawInput};

struct DragValueHarness {
    ctx: Context,
    value: f64,
    changes: usize,
    update_while_editing: bool,
}

impl DragValueHarness {
    fn new(value: f64, update_while_editing: bool) -> Self {
        Self {
            ctx: Context::default(),
            value,
            changes: 0,
            update_while_editing,
        }
    }

    fn run(&mut self, events: Vec<Event>) {
        let mut output = self.ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let response = ui.add(
                    DragValue::new(&mut self.value).update_while_editing(self.update_while_editing),
                );
                if response.changed() {
                    self.changes += 1;
                }
            },
        );
        output.textures_delta.clear();
    }

    fn press(&mut self, key: Key) {
        self.run(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }]);
    }

    fn type_text(&mut self, text: &str) {
        self.run(vec![Event::Text(text.to_owned())]);
    }
}

/// Gaining and losing focus without editing the text must not change the value.
///
/// Regression test for <https://github.com/emilk/egui/issues/9363>.
#[test]
fn drag_value_unchanged_after_focus_cycle() {
    for update_while_editing in [true, false] {
        let mut harness = DragValueHarness::new(0.001, update_while_editing);
        harness.run(vec![]);
        harness.press(Key::Tab);
        harness.run(vec![]);
        harness.press(Key::Tab);
        harness.run(vec![]);
        harness.run(vec![]);

        assert_eq!(harness.value, 0.001);
        assert_eq!(harness.changes, 0, "Nothing was edited, so nothing changed");
    }
}

/// Typing a value and then leaving the field with Tab must still apply the typed value.
#[test]
fn drag_value_applies_typed_value_on_focus_loss_with_update_while_editing() {
    let mut harness = DragValueHarness::new(0.0, true);
    harness.run(vec![]);
    harness.press(Key::Tab);
    harness.run(vec![]);
    harness.type_text("42.5");
    harness.run(vec![]);
    harness.press(Key::Tab);
    harness.run(vec![]);
    harness.run(vec![]);

    assert_eq!(harness.value, 42.5);
    assert_eq!(harness.changes, 1, "The typed value should change once");
}

/// Typing a value and then leaving the field with Tab must still apply the typed value,
/// also when the value is only updated on focus loss.
#[test]
fn drag_value_applies_typed_value_on_focus_loss_without_update_while_editing() {
    let mut harness = DragValueHarness::new(0.0, false);
    harness.run(vec![]);
    harness.press(Key::Tab);
    harness.run(vec![]);
    harness.type_text("42.5");
    harness.run(vec![]);
    assert_eq!(harness.value, 0.0, "Still typing, so nothing applied yet");
    harness.press(Key::Tab);
    harness.run(vec![]);
    harness.run(vec![]);

    assert_eq!(harness.value, 42.5);
    assert_eq!(harness.changes, 1, "The typed value should change once");
}

/// Pressing Escape while editing must still discard text that hasn't been applied yet.
#[test]
fn drag_value_discards_typed_value_on_escape_without_update_while_editing() {
    let mut harness = DragValueHarness::new(50.0, false);
    harness.run(vec![]);
    harness.press(Key::Tab);
    harness.run(vec![]);
    harness.type_text("7");
    harness.run(vec![]);
    harness.press(Key::Escape);
    harness.run(vec![]);
    harness.run(vec![]);

    assert_eq!(harness.value, 50.0);
    assert_eq!(harness.changes, 0, "Escape should discard the typed text");
}
