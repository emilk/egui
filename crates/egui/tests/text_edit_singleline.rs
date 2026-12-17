//! A singleline [`TextEdit`] must never contain a line break.
//!
//! A line break in the buffer is laid out as a second row, which the singleline widget clips
//! away, and it makes the cursor indices refer to characters that are not visible.
//! Pasting already replaces line breaks with spaces
//! (<https://github.com/emilk/egui/issues/7389>); text and IME events must do the same.

use egui::{Context, Event, Id, ImeEvent, RawInput, Rect, TextEdit, pos2, vec2};

/// Show a singleline `TextEdit` for one pass, with the given events.
fn pass(ctx: &Context, id: Id, text: &mut String, events: Vec<Event>) {
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            focused: true,
            ..Default::default()
        },
        |ui| {
            ui.add(TextEdit::singleline(text).id(id));
        },
    );
    output.textures_delta.clear(); // No renderer here to consume the font atlas.
}

/// The text of a focused singleline `TextEdit` after one pass with the given events.
fn text_after(events: Vec<Event>) -> String {
    let ctx = Context::default();
    let id = Id::unique("singleline_text_edit");
    let mut text = String::new();
    pass(&ctx, id, &mut text, vec![]);
    ctx.memory_mut(|mem| mem.request_focus(id));
    pass(&ctx, id, &mut text, vec![]);
    pass(&ctx, id, &mut text, events);
    text
}

#[test]
fn text_events_do_not_put_line_breaks_in_a_singleline_text_edit() {
    // A line break becomes a space, like when pasting:
    assert_eq!(text_after(vec![Event::Text("a\nb".to_owned())]), "a b");
    assert_eq!(text_after(vec![Event::Text("a\r\nb".to_owned())]), "a  b");

    // Text that is only line breaks is handled by the `Enter` key:
    assert_eq!(text_after(vec![Event::Text("\r\n".to_owned())]), "");
}

#[test]
fn ime_events_do_not_put_line_breaks_in_a_singleline_text_edit() {
    let preedit = |text: &str| {
        Event::Ime(ImeEvent::Preedit {
            text: text.to_owned(),
            active_range_chars: None,
        })
    };

    // A line break becomes a space, like when pasting:
    assert_eq!(text_after(vec![preedit("a\nb")]), "a b");

    // Committing replaces the pre-edit text:
    assert_eq!(
        text_after(vec![
            preedit("ab"),
            Event::Ime(ImeEvent::Commit("c\r\nd".to_owned())),
        ]),
        "c  d"
    );
}
