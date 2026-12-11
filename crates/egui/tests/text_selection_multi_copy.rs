//! Regression tests for copying a multi-widget label text selection.
//!
//! When a drag that started in one label is released just past that label's edge,
//! the neighbouring label only touches the selection at its very edge.
//! It must not contribute its whole text to the clipboard.

use core::cell::Cell;
use egui::{
    Context, Event, Label, OutputCommand, PlatformOutput, PointerButton, Pos2, RawInput, Rect, Vec2,
};

struct FrameResult {
    platform: PlatformOutput,
    first: Rect,
    second: Rect,
}

fn frame(ctx: &Context, events: Vec<Event>) -> FrameResult {
    let first = Cell::new(Rect::NOTHING);
    let second = Cell::new(Rect::NOTHING);
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 200.0))),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing = Vec2::ZERO;
            first.set(ui.add(Label::new("b37cc68")).rect);
            second.set(ui.add(Label::new("neighbour")).rect);
        });
    });
    output.textures_delta.clear();
    FrameResult {
        platform: output.platform_output,
        first: first.get(),
        second: second.get(),
    }
}

fn copied_text(output: &PlatformOutput) -> Vec<String> {
    output
        .commands
        .iter()
        .filter_map(|command| match command {
            OutputCommand::CopyText(text) => Some(text.clone()),
            _ => None,
        })
        .collect()
}

fn press(ctx: &Context, pos: Pos2) {
    frame(
        ctx,
        vec![
            Event::PointerMoved(pos),
            Event::PointerButton {
                pos,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
}

fn release(ctx: &Context, pos: Pos2) {
    frame(ctx, vec![Event::PointerMoved(pos)]);
    frame(
        ctx,
        vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
}

fn copy(ctx: &Context) -> Vec<String> {
    copied_text(&frame(ctx, vec![Event::Copy]).platform)
}

#[test]
fn releasing_past_the_right_edge_does_not_copy_the_next_label() {
    let ctx = Context::default();
    let f0 = frame(&ctx, vec![]);
    let y = f0.first.center().y;

    press(&ctx, Pos2::new(f0.first.right() - 10.0, y));
    release(&ctx, Pos2::new(f0.second.left() + 2.0, y));

    let copied = copy(&ctx);
    assert!(
        !copied.iter().any(|text| text.contains("neighbour")),
        "copied the neighbouring run: {copied:?}"
    );
    // The selection only covers the end of the first label:
    assert!(
        copied.iter().all(|text| "b37cc68".ends_with(text.as_str())),
        "copied: {copied:?}"
    );
}
