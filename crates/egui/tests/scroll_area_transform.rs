//! Regression test for <https://github.com/emilk/egui/issues/9057>.
//!
//! Drag-to-scroll used the pointer motion in global (window) points, so on a
//! scaled layer the content ran ahead of the pointer. The scroll offset lives
//! in the scroll area's own coordinate space, so the motion must be converted
//! into that space first.

use egui::{
    Area, Context, Event, Label, LayerId, Modifiers, Order, PointerButton, Pos2, RawInput, Rect,
    ScrollArea, Vec2, containers::scroll_area::ScrollSource, emath::TSTransform, pos2, vec2,
};

struct Output {
    offset: Vec2,
    layer_id: LayerId,
    inner_rect: Rect,
}

/// Run one pass with a scroll area inside an area.
fn pass(ctx: &Context, events: Vec<Event>) -> Output {
    let mut offset = Vec2::ZERO;
    let mut inner_rect = Rect::NOTHING;
    let mut layer_id = None;
    let output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 800.0))),
            events,
            ..Default::default()
        },
        |ui| {
            let area = Area::new(ui.make_persistent_id("transformed_scroll_area"))
                .order(Order::Middle)
                .default_pos(pos2(20.0, 20.0))
                .constrain(false)
                .movable(false)
                .show(ui.ctx(), |ui| {
                    let scroll = ScrollArea::vertical()
                        .scroll_source(ScrollSource::DRAG)
                        .show(ui, |ui| {
                            for i in 0..100 {
                                // Non-selectable, so that dragging the content
                                // scrolls instead of selecting text:
                                ui.add(Label::new(format!("line {i}")).selectable(false));
                            }
                        });
                    offset = scroll.state.clamped_offset();
                    inner_rect = scroll.inner_rect;
                });
            layer_id = Some(area.response.layer_id);
        },
    );
    output.drop_without_applying_deltas();
    Output {
        offset,
        layer_id: layer_id.expect("the area should have a layer"),
        inner_rect,
    }
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn drag_to_scroll_follows_layer_transform() {
    let ctx = Context::default();
    pass(&ctx, vec![]);

    let transform = TSTransform::from_scaling(2.0);
    let second = pass(&ctx, vec![]);
    ctx.set_transform_layer(second.layer_id, transform);
    let third = pass(&ctx, vec![]);
    assert_eq!(third.offset, Vec2::ZERO);

    // Hover, press and drag 50 points up, all in global (window) space.
    let start_global = transform * third.inner_rect.center();
    pass(&ctx, vec![Event::PointerMoved(start_global)]);
    pass(&ctx, vec![press(start_global, true)]);
    let end_global = start_global + vec2(0.0, -50.0);
    let dragged = pass(&ctx, vec![Event::PointerMoved(end_global)]);
    pass(&ctx, vec![press(end_global, false)]);

    // The content is in the layer's space, so 50 global points are 25 layer points.
    assert!(
        (dragged.offset.y - 25.0).abs() < 0.5,
        "dragging 50 global points on a 2x layer should scroll 25 points, but scrolled {}",
        dragged.offset.y
    );
    assert_eq!(dragged.offset.x, 0.0);
}
