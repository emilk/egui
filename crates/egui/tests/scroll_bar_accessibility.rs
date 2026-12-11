//! The scroll bar of a [`ScrollArea`] is a range widget.
//!
//! It has to tell assistive technologies which axis it scrolls and how far
//! through the content the view is. Before this test the AccessKit node was a
//! bare `ScrollBar` with no orientation and no value, so a screen reader could
//! not read the position, let alone operate it.

use egui::{
    Context, RawInput, Rect, Role, ScrollArea, Vec2,
    accesskit::{Node, Orientation, TreeUpdate},
    pos2, vec2,
};

fn input() -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(300.0, 200.0))),
        ..Default::default()
    }
}

fn scroll_bar(update: &TreeUpdate) -> &Node {
    update
        .nodes
        .iter()
        .find_map(|(_, node)| (node.role() == Role::ScrollBar).then_some(node))
        .expect("no scroll bar in the AccessKit tree")
}

#[test]
fn scroll_bar_reports_its_axis_and_position() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    ctx.global_style_mut(|style| style.animation_time = 0.0);

    let mut offset = Vec2::ZERO;
    let mut run = |scroll_to: Option<f32>| -> TreeUpdate {
        let mut out = ctx.run_ui(input(), |ui| {
            let mut area = ScrollArea::vertical();
            if let Some(y) = scroll_to {
                area = area.vertical_scroll_offset(y);
            }
            let out = area.show(ui, |ui| {
                // Font independent: the content is taller than the viewport.
                ui.add_space(1000.0);
            });
            offset = out.state.clamped_offset();
        });
        let update = out
            .platform_output
            .accesskit_update
            .take()
            .expect("AccessKit is enabled, so there is a tree update");
        out.drop_without_applying_deltas();
        update
    };

    // Frame 1: at the top.
    let update = run(None);
    let bar = scroll_bar(&update);
    assert_eq!(
        bar.orientation(),
        Some(Orientation::Vertical),
        "a vertical scroll area has a vertical scroll bar"
    );
    assert_eq!(bar.numeric_value(), Some(0.0));
    assert_eq!(bar.min_numeric_value(), Some(0.0));
    let max = bar
        .max_numeric_value()
        .expect("the scroll bar needs a maximum");
    assert!(
        max > 0.0,
        "the content is taller than the viewport, so the bar can move: {max}"
    );

    // Frame 2: scrolled down, the value follows the offset.
    let update = run(Some(150.0));
    assert_eq!(offset.y, 150.0, "the area should be scrolled");
    let bar = scroll_bar(&update);
    assert_eq!(bar.numeric_value(), Some(f64::from(offset.y)));
}
