//! Regression test for <https://github.com/emilk/egui/issues/9191>:
//! a label text selection must survive scrolling its endpoints out of view.
//!
//! With `multi_widget_text_select` on (the default), dragging a selection across
//! two labels and then scrolling them out of the viewport used to deselect
//! everything: the highlight vanished and Ctrl+C copied nothing.

use core::cell::Cell;
use egui::{
    Context, Event, Label, OutputCommand, PlatformOutput, PointerButton, Pos2, RawInput, Rect,
    ScrollArea, Vec2, text_selection::LabelSelectionState,
};

const SCREEN: Vec2 = Vec2::new(400.0, 200.0);

fn frame(ctx: &Context, scroll_offset: f32, events: Vec<Event>) -> (PlatformOutput, Rect, Rect) {
    let first = Cell::new(Rect::NOTHING);
    let second = Cell::new(Rect::NOTHING);
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN)),
        events,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| {
        ScrollArea::vertical()
            .vertical_scroll_offset(scroll_offset)
            .show(ui, |ui| {
                first.set(ui.add(Label::new("first selected line")).rect);
                second.set(ui.add(Label::new("second selected line")).rect);
                for i in 0..20 {
                    ui.add(Label::new(format!("filler line {i}")));
                }
            });
    });
    output.textures_delta.clear();
    (output.platform_output, first.get(), second.get())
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

fn has_selection(ctx: &Context) -> bool {
    ctx.plugin::<LabelSelectionState>().lock().has_selection()
}

fn press(ctx: &Context, pos: Pos2) {
    frame(
        ctx,
        0.0,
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

fn drag_to(ctx: &Context, pos: Pos2) {
    frame(ctx, 0.0, vec![Event::PointerMoved(pos)]);
}

fn release(ctx: &Context, pos: Pos2) {
    frame(ctx, 0.0, vec![Event::PointerMoved(pos)]);
    frame(
        ctx,
        0.0,
        vec![Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
}

fn copy(ctx: &Context, scroll_offset: f32) -> Vec<String> {
    copied_text(&frame(ctx, scroll_offset, vec![Event::Copy]).0)
}

#[test]
fn selection_survives_scrolling_its_endpoints_out_of_view() {
    let ctx = Context::default();
    let (_, first, second) = frame(&ctx, 0.0, vec![]);
    assert!(first.min.y >= 0.0, "first label should start on screen");
    let y1 = first.center().y;
    let y2 = second.center().y;

    // Drag a selection from the start of the first label to the end of the second.
    press(&ctx, Pos2::new(first.left() + 2.0, y1));
    drag_to(&ctx, Pos2::new(second.right() - 2.0, y2));
    release(&ctx, Pos2::new(second.right() - 2.0, y2));

    assert!(has_selection(&ctx), "no selection after the drag");
    let copied = copy(&ctx, 0.0);
    assert!(
        copied.iter().any(|t| t.contains("first selected line")),
        "first label missing from copy: {copied:?}"
    );
    assert!(
        copied.iter().any(|t| t.contains("second selected line")),
        "second label missing from copy: {copied:?}"
    );

    // Scroll both labels out of the viewport. The selection must stay alive.
    let _ = frame(&ctx, 300.0, vec![]);
    let _ = frame(&ctx, 300.0, vec![]);
    assert!(
        has_selection(&ctx),
        "selection died when its endpoints scrolled out of view"
    );
    let copied = copy(&ctx, 300.0);
    assert!(
        copied.iter().any(|t| t.contains("first selected line")),
        "first label missing from copy after scroll: {copied:?}"
    );
    assert!(
        copied.iter().any(|t| t.contains("second selected line")),
        "second label missing from copy after scroll: {copied:?}"
    );

    // Scroll back: the selection is still there.
    let _ = frame(&ctx, 0.0, vec![]);
    assert!(has_selection(&ctx), "selection died after scrolling back");
    let copied = copy(&ctx, 0.0);
    assert!(
        copied.iter().any(|t| t.contains("first selected line")),
        "first label missing from copy after scrolling back: {copied:?}"
    );
}

#[test]
fn selection_inside_one_label_survives_scrolling_out_of_view() {
    let ctx = Context::default();
    let (_, first, _) = frame(&ctx, 0.0, vec![]);
    let y = first.center().y;

    // Select part of the first label only.
    press(&ctx, Pos2::new(first.left() + 2.0, y));
    drag_to(&ctx, Pos2::new(first.left() + 60.0, y));
    release(&ctx, Pos2::new(first.left() + 60.0, y));

    assert!(has_selection(&ctx), "no selection after the drag");
    let copied = copy(&ctx, 0.0);
    assert!(
        copied.iter().any(|t| !t.is_empty()),
        "nothing copied before scroll: {copied:?}"
    );

    // Scroll the label out of the viewport. The selection must stay alive.
    let _ = frame(&ctx, 300.0, vec![]);
    let _ = frame(&ctx, 300.0, vec![]);
    assert!(
        has_selection(&ctx),
        "single-label selection died when scrolled out of view"
    );
    let copied = copy(&ctx, 300.0);
    assert!(
        copied.iter().any(|t| !t.is_empty()),
        "nothing copied after scroll: {copied:?}"
    );
}
