#![expect(clippy::print_stderr)]

use egui::{
    Context, Event, IMEPurpose, Id, ImeEvent, Key, Modifiers, Pos2, RawInput, Rect, ScrollArea,
    TextEdit, vec2,
};

#[test]
fn select_all_keeps_the_multiline_scroll_position() {
    let context = Context::default();
    let editor_id = Id::unique("editor");
    context.memory_mut(|memory| memory.request_focus(editor_id));

    let original = "One short line.\n".repeat(200);
    let mut text = original.clone();
    let command_frame = 3;
    let mut offsets = Vec::new();

    for frame in 0..=command_frame + 8 {
        let events = if frame == command_frame {
            vec![Event::Key {
                key: Key::A,
                physical_key: None,
                pressed: true,
                repeat: false,
                modifiers: Modifiers {
                    ctrl: true,
                    command: true,
                    ..Modifiers::NONE
                },
            }]
        } else {
            Vec::new()
        };

        let mut scroll_output = None;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 240.0))),
                time: Some(frame as f64 * 0.1),
                events,
                ..Default::default()
            },
            |ui| {
                let mut area = ScrollArea::vertical();
                if frame == 1 {
                    area = area.vertical_scroll_offset(480.0);
                }
                scroll_output = Some(area.show(ui, |ui| {
                    TextEdit::multiline(&mut text).id(editor_id).show(ui)
                }));
            },
        );
        output.textures_delta.clear();

        let Some(scroll) = scroll_output else {
            panic!("The ScrollArea was not shown");
        };
        let offset = scroll.state.clamped_offset().y;
        offsets.push(offset);

        if frame + 1 == command_frame {
            let max_offset = scroll.content_size.y - scroll.inner_rect.height();
            assert!(offset > 0.0 && offset < max_offset);
            assert!(scroll.inner.response.has_focus());
            assert_eq!(offset, offsets[1], "the initial scroll should have settled");
            eprintln!("initial offset {offset}, maximum {max_offset}");
        }
        if frame == command_frame {
            assert!(scroll.inner.response.has_focus());
            let selection = scroll.inner.cursor_range.map(|range| {
                let range = range.as_sorted_char_range();
                range.start.0..range.end.0
            });
            assert_eq!(selection, Some(0..original.chars().count()));
            assert!(!scroll.inner.response.changed());
            assert_eq!(text, original);
            eprintln!("selection {selection:?}, text unchanged");
        }
    }

    let before = offsets[command_frame - 1];
    let after = &offsets[command_frame..];
    eprintln!("scroll offsets before Select All {before}, command and idle frames {after:?}");
    assert!(after.iter().all(|&offset| offset == before));
}

fn key(key: Key, modifiers: Modifiers) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers,
    }
}

/// Moving the cursor after Select All should still scroll the cursor into view.
#[test]
fn cursor_navigation_after_select_all_still_scrolls() {
    let context = Context::default();
    let editor_id = Id::unique("editor");
    context.memory_mut(|memory| memory.request_focus(editor_id));

    let mut text = "One short line.\n".repeat(200);
    let mut offsets = Vec::new();
    let mut max_offset = 0.0;

    for frame in 0..=11 {
        let events = match frame {
            3 => vec![key(
                Key::A,
                Modifiers {
                    ctrl: true,
                    command: true,
                    ..Modifiers::NONE
                },
            )],
            5 => vec![key(Key::ArrowRight, Modifiers::NONE)],
            _ => Vec::new(),
        };

        let mut scroll_output = None;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 240.0))),
                time: Some(frame as f64 * 0.1),
                events,
                ..Default::default()
            },
            |ui| {
                let mut area = ScrollArea::vertical();
                if frame == 1 {
                    area = area.vertical_scroll_offset(480.0);
                }
                scroll_output = Some(area.show(ui, |ui| {
                    TextEdit::multiline(&mut text).id(editor_id).show(ui)
                }));
            },
        );
        output.textures_delta.clear();

        let Some(scroll) = scroll_output else {
            panic!("The ScrollArea was not shown");
        };
        offsets.push(scroll.state.clamped_offset().y);
        max_offset = scroll.content_size.y - scroll.inner_rect.height();
    }

    assert_eq!(offsets[3], offsets[1], "Select All should not scroll");
    assert_eq!(offsets[4], offsets[1], "Select All should not scroll");
    assert!(
        (offsets[11] - max_offset).abs() < 0.01,
        "moving the cursor after Select All should scroll it into view: {offsets:?}"
    );
    assert!(offsets[11] > offsets[4]);
}

fn ctrl_a() -> Event {
    key(
        Key::A,
        Modifiers {
            ctrl: true,
            command: true,
            ..Modifiers::NONE
        },
    )
}

/// Select All while an IME preedit from an earlier frame is still active must still
/// scroll the IME cursor rect into view, as it did before the Select All fix.
#[test]
fn select_all_with_active_ime_preedit_scrolls_ime_cursor_into_view() {
    let context = Context::default();
    let editor_id = Id::unique("editor");
    context.memory_mut(|memory| memory.request_focus(editor_id));

    let original = "One short line.\n".repeat(200);
    let mut text = original.clone();
    let preedit_frame = 2;
    let command_frame = 10;
    let end_frame = command_frame + 10;
    let mut offsets = Vec::new();
    let mut final_viewport = None;
    let mut final_cursor_rect = None;
    let mut final_max_offset = 0.0;

    for frame in 0..=end_frame {
        let events = if frame == preedit_frame {
            vec![Event::Ime(ImeEvent::Preedit {
                text: "abc".to_owned(),
                active_range_chars: None,
            })]
        } else if frame == command_frame {
            vec![ctrl_a()]
        } else {
            Vec::new()
        };

        let mut scroll_output = None;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 240.0))),
                time: Some(frame as f64 * 0.1),
                events,
                focused: true,
                ..Default::default()
            },
            |ui| {
                let mut area = ScrollArea::vertical();
                if frame == 1 {
                    area = area.vertical_scroll_offset(480.0);
                }
                scroll_output = Some(area.show(ui, |ui| {
                    TextEdit::multiline(&mut text)
                        .id(editor_id)
                        .cursor_at_end(false)
                        .show(ui)
                }));
            },
        );
        output.textures_delta.clear();

        let Some(scroll) = scroll_output else {
            panic!("The ScrollArea was not shown");
        };
        let offset = scroll.state.clamped_offset().y;
        let ime = output.platform_output.ime;
        offsets.push(offset);

        if frame == preedit_frame {
            assert!(scroll.inner.response.has_focus());
            assert!(
                text.starts_with("abc"),
                "the IME preedit should have been inserted into the text"
            );
            assert!(
                ime.is_some(),
                "the focused TextEdit should emit IME output while composing"
            );
            eprintln!("preedit frame: offset {offset}, IME output {ime:?}");
        }

        if frame == command_frame {
            assert!(scroll.inner.response.has_focus());
            let selection = scroll.inner.cursor_range.map(|range| {
                let range = range.as_sorted_char_range();
                range.start.0..range.end.0
            });
            assert_eq!(selection, Some(0..text.chars().count()));
            assert!(!scroll.inner.response.changed());
            assert_eq!(text, format!("abc{original}"));
            eprintln!(
                "command frame: offset {offset}, viewport {:?}, IME cursor {:?}",
                scroll.inner_rect,
                ime.map(|ime| ime.cursor_rect)
            );
        }

        if frame == end_frame {
            let ime = ime.expect("IME output should still be emitted while composing");
            assert_eq!(ime.purpose, IMEPurpose::Normal);
            final_viewport = Some(scroll.inner_rect);
            final_cursor_rect = Some(ime.cursor_rect);
            final_max_offset = scroll.content_size.y - scroll.inner_rect.height();
        }
    }

    let before = offsets[command_frame - 1];
    let viewport = final_viewport.expect("final frame should have run");
    let cursor_rect = final_cursor_rect.expect("final frame should have run");
    eprintln!(
        "offsets before Select All {before}, command and idle frames {:?}, max {final_max_offset}, viewport {viewport:?}, IME cursor {cursor_rect:?}",
        &offsets[command_frame..]
    );
    assert!(
        (offsets[end_frame] - final_max_offset).abs() < 0.01,
        "Ctrl+A while composing should scroll the IME cursor into view: {offsets:?}"
    );
    assert!(
        offsets[end_frame] > before,
        "Ctrl+A while composing should scroll toward the end: {offsets:?}"
    );
    assert!(
        viewport.expand(2.0).contains_rect(cursor_rect),
        "the IME cursor rect {cursor_rect:?} should be inside the viewport {viewport:?}"
    );
}

/// Ctrl+Shift+End produces the same selection range as Ctrl+A when the caret is at
/// the start, but it is cursor navigation and must still scroll the cursor into view.
#[test]
fn ctrl_shift_end_still_scrolls_to_cursor() {
    let context = Context::default();
    let editor_id = Id::unique("editor");
    context.memory_mut(|memory| memory.request_focus(editor_id));

    let mut text = "One short line.\n".repeat(200);
    let command_frame = 3;
    let end_frame = command_frame + 10;
    let mut offsets = Vec::new();
    let mut final_viewport = None;
    let mut final_cursor_rect = None;
    let mut final_max_offset = 0.0;

    for frame in 0..=end_frame {
        let events = if frame == command_frame {
            vec![key(
                Key::End,
                Modifiers {
                    ctrl: true,
                    shift: true,
                    ..Modifiers::NONE
                },
            )]
        } else {
            Vec::new()
        };

        let mut scroll_output = None;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 240.0))),
                time: Some(frame as f64 * 0.1),
                events,
                focused: true,
                ..Default::default()
            },
            |ui| {
                let mut area = ScrollArea::vertical();
                if frame == 1 {
                    area = area.vertical_scroll_offset(480.0);
                }
                scroll_output = Some(area.show(ui, |ui| {
                    TextEdit::multiline(&mut text)
                        .id(editor_id)
                        .cursor_at_end(false)
                        .show(ui)
                }));
            },
        );
        output.textures_delta.clear();

        let Some(scroll) = scroll_output else {
            panic!("The ScrollArea was not shown");
        };
        let offset = scroll.state.clamped_offset().y;
        let ime = output.platform_output.ime;
        offsets.push(offset);

        if frame == command_frame {
            assert!(scroll.inner.response.has_focus());
            let selection = scroll.inner.cursor_range.map(|range| {
                let range = range.as_sorted_char_range();
                range.start.0..range.end.0
            });
            assert_eq!(selection, Some(0..text.chars().count()));
            assert!(!scroll.inner.response.changed());
        }

        if frame == end_frame {
            let ime = ime.expect("focused TextEdit should emit IME output");
            final_viewport = Some(scroll.inner_rect);
            final_cursor_rect = Some(ime.cursor_rect);
            final_max_offset = scroll.content_size.y - scroll.inner_rect.height();
        }
    }

    let before = offsets[command_frame - 1];
    let viewport = final_viewport.expect("final frame should have run");
    let cursor_rect = final_cursor_rect.expect("final frame should have run");
    eprintln!(
        "Ctrl+Shift+End offsets before {before}, command and idle frames {:?}, max {final_max_offset}, viewport {viewport:?}, cursor {cursor_rect:?}",
        &offsets[command_frame..]
    );
    assert!(
        offsets[end_frame] > before,
        "Ctrl+Shift+End should scroll toward the cursor: {offsets:?}"
    );
    assert!(
        (offsets[end_frame] - final_max_offset).abs() < 0.01,
        "Ctrl+Shift+End should scroll the primary cursor into view: {offsets:?}"
    );
    assert!(
        viewport.expand(2.0).contains_rect(cursor_rect),
        "the primary cursor rect {cursor_rect:?} should be inside the viewport {viewport:?}"
    );
}

/// Single-line Select All keeps its previous behavior and still scrolls the primary
/// cursor into view (horizontally here, since the text is not clipped).
#[test]
fn select_all_singleline_still_scrolls_to_cursor() {
    let context = Context::default();
    let editor_id = Id::unique("editor");
    context.memory_mut(|memory| memory.request_focus(editor_id));

    let mut text = "x".repeat(400);
    let command_frame = 3;
    let end_frame = command_frame + 10;
    let mut offsets = Vec::new();
    let mut final_viewport = None;
    let mut final_cursor_rect = None;
    let mut final_max_offset = 0.0;

    for frame in 0..=end_frame {
        let events = if frame == command_frame {
            vec![ctrl_a()]
        } else {
            Vec::new()
        };

        let mut scroll_output = None;
        let mut output = context.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(320.0, 240.0))),
                time: Some(frame as f64 * 0.1),
                events,
                focused: true,
                ..Default::default()
            },
            |ui| {
                scroll_output = Some(ScrollArea::horizontal().show(ui, |ui| {
                    TextEdit::singleline(&mut text)
                        .id(editor_id)
                        .clip_text(false)
                        .cursor_at_end(false)
                        .show(ui)
                }));
            },
        );
        output.textures_delta.clear();

        let Some(scroll) = scroll_output else {
            panic!("The ScrollArea was not shown");
        };
        let offset = scroll.state.clamped_offset().x;
        let ime = output.platform_output.ime;
        offsets.push(offset);

        if frame == command_frame {
            assert!(scroll.inner.response.has_focus());
            let selection = scroll.inner.cursor_range.map(|range| {
                let range = range.as_sorted_char_range();
                range.start.0..range.end.0
            });
            assert_eq!(selection, Some(0..text.chars().count()));
            assert!(!scroll.inner.response.changed());
        }

        if frame == end_frame {
            let ime = ime.expect("focused TextEdit should emit IME output");
            final_viewport = Some(scroll.inner_rect);
            final_cursor_rect = Some(ime.cursor_rect);
            final_max_offset = scroll.content_size.x - scroll.inner_rect.width();
        }
    }

    let before = offsets[command_frame - 1];
    let viewport = final_viewport.expect("final frame should have run");
    let cursor_rect = final_cursor_rect.expect("final frame should have run");
    eprintln!(
        "single-line offsets before {before}, command and idle frames {:?}, max {final_max_offset}, viewport {viewport:?}, cursor {cursor_rect:?}",
        &offsets[command_frame..]
    );
    assert!(
        offsets[end_frame] > before,
        "single-line Select All should still scroll toward the cursor: {offsets:?}"
    );
    assert!(
        (offsets[end_frame] - final_max_offset).abs() < 0.01,
        "single-line Select All should scroll the primary cursor into view: {offsets:?}"
    );
    assert!(
        viewport.expand(2.0).contains_rect(cursor_rect),
        "the primary cursor rect {cursor_rect:?} should be inside the viewport {viewport:?}"
    );
}
