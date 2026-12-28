//! Tab and Shift+Tab in a multiline `TextEdit` that keeps the focus on Tab.

use egui::{Context, Event, Id, Key, Modifiers, RawInput, TextEdit};

/// Select everything in a code editor, and then press each key in turn.
fn select_all_and_press(text: &str, keys: &[(Modifiers, Key)]) -> String {
    let ctx = Context::default();
    let mut text = text.to_owned();
    let id = Id::unique("editor");

    let select_all = (Modifiers::COMMAND, Key::A);
    let mut frames = vec![vec![]];
    for &(modifiers, key) in core::iter::once(&select_all).chain(keys) {
        frames.push(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
    }

    for events in frames {
        let input = RawInput {
            events,
            ..Default::default()
        };
        ctx.run_ui(input, |ui| {
            ui.memory_mut(|mem| mem.request_focus(id));
            ui.add(TextEdit::multiline(&mut text).id(id).code_editor());
        })
        .drop_without_applying_deltas();
    }

    text
}

const TAB: (Modifiers, Key) = (Modifiers::NONE, Key::Tab);
const SHIFT_TAB: (Modifiers, Key) = (Modifiers::SHIFT, Key::Tab);

#[test]
fn tab_indents_the_selected_lines() {
    let text = "a\n    b\n\nc\n";
    let indented = "\ta\n\t    b\n\n\tc\n";
    assert_eq!(select_all_and_press(text, &[TAB]), indented);

    // The lines stay selected:
    assert_eq!(select_all_and_press(text, &[TAB, SHIFT_TAB]), text);
}

#[test]
fn shift_tab_unindents_the_selected_lines() {
    assert_eq!(
        select_all_and_press("    let a = 1;\n\tlet b = 2;\nlet c = 3;\n", &[SHIFT_TAB]),
        "let a = 1;\nlet b = 2;\nlet c = 3;\n"
    );
}

#[test]
fn shift_tab_does_not_delete_a_selection_within_a_line() {
    assert_eq!(
        select_all_and_press("let a = 1;", &[SHIFT_TAB]),
        "let a = 1;"
    );
}

#[test]
fn tab_replaces_a_selection_within_a_line() {
    assert_eq!(select_all_and_press("let a = 1;", &[TAB]), "\t");
}
