//! Moving the text cursor is not an edit, so it must not affect undo and redo.

use egui::{Context, Event, Id, Key, Modifiers, RawInput, TextEdit};

struct Editor {
    ctx: Context,
    text: String,
    time: f64,
}

impl Editor {
    /// An editor where the user typed `hello` and then paused.
    fn with_hello() -> Self {
        let mut editor = Self {
            ctx: Context::default(),
            text: String::new(),
            time: 0.0,
        };
        editor.frame(vec![]);
        editor.type_and_pause("hello");
        editor
    }

    fn frame(&mut self, events: Vec<Event>) {
        self.time += 0.01;
        let input = RawInput {
            events,
            time: Some(self.time),
            ..Default::default()
        };
        let id = Id::unique("editor");
        self.ctx
            .run_ui(input, |ui| {
                ui.memory_mut(|mem| mem.request_focus(id));
                ui.add(TextEdit::singleline(&mut self.text).id(id));
            })
            .drop_without_applying_deltas();
    }

    fn type_and_pause(&mut self, text: &str) {
        self.frame(vec![Event::Text(text.to_owned())]);
        self.pause();
    }

    /// Wait long enough for the undoer to add an undo point.
    fn pause(&mut self) {
        self.time += 1.5;
        self.frame(vec![]);
    }

    fn press(&mut self, modifiers: Modifiers, key: Key) {
        self.frame(vec![Event::Key {
            key,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers,
        }]);
    }

    fn undo(&mut self) {
        self.press(Modifiers::COMMAND, Key::Z);
    }

    fn redo(&mut self) {
        self.press(Modifiers::COMMAND, Key::Y);
    }
}

#[test]
fn moving_the_cursor_adds_no_undo_steps() {
    let mut editor = Editor::with_hello();
    for i in 0..200 {
        let key = if i % 2 == 0 {
            Key::ArrowLeft
        } else {
            Key::ArrowRight
        };
        editor.press(Modifiers::NONE, key);
        editor.pause();
    }

    editor.undo();
    assert_eq!(editor.text, "", "One undo should remove the typed text");
}

#[test]
fn moving_the_cursor_keeps_the_redos() {
    let mut editor = Editor::with_hello();
    editor.type_and_pause(" world");

    editor.undo();
    assert_eq!(editor.text, "hello");

    editor.press(Modifiers::NONE, Key::ArrowLeft);
    editor.pause();
    editor.redo();
    assert_eq!(editor.text, "hello world");
}

#[test]
fn an_edit_after_undo_still_clears_the_redos() {
    let mut editor = Editor::with_hello();
    editor.type_and_pause(" world");

    editor.undo();
    editor.type_and_pause("!");
    editor.redo();
    assert_eq!(editor.text, "hello!");
}

#[test]
fn undo_puts_the_cursor_back_where_the_edit_was_made() {
    let mut editor = Editor::with_hello();
    for _ in 0..4 {
        editor.press(Modifiers::NONE, Key::ArrowLeft);
    }
    editor.type_and_pause("X");
    assert_eq!(editor.text, "hXello");

    editor.press(Modifiers::NONE, Key::End);
    editor.undo();
    assert_eq!(editor.text, "hello");

    editor.type_and_pause("Y");
    assert_eq!(editor.text, "hYello");
}
