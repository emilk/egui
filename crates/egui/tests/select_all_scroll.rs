#![expect(clippy::print_stderr)]

use egui::{Context, Event, Id, Key, Modifiers, Pos2, RawInput, Rect, ScrollArea, TextEdit, vec2};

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
