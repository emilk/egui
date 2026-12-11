//! Wheel and trackpad scroll deltas are in global (window) points, but the
//! [`ScrollArea`] offset is in the scroll area's own coordinate space. On a
//! scaled layer the content must therefore move by the layer-space delta, or
//! it scrolls faster than the wheel/trackpad says.

use egui::{
    Area, Context, Event, Label, LayerId, Modifiers, MouseWheelSource, MouseWheelUnit, Order, Pos2,
    RawInput, Rect, ScrollArea, TouchPhase, Vec2, emath::TSTransform, pos2, vec2,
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
            let area = Area::new(ui.make_persistent_id("transformed_wheel_scroll_area"))
                .order(Order::Middle)
                .default_pos(pos2(20.0, 20.0))
                .constrain(false)
                .movable(false)
                .show(ui.ctx(), |ui| {
                    let scroll = ScrollArea::vertical().show(ui, |ui| {
                        for i in 0..100 {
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

#[test]
fn wheel_scroll_follows_layer_transform() {
    let ctx = Context::default();
    pass(&ctx, vec![]);

    let transform = TSTransform::from_scaling(2.0);
    let second = pass(&ctx, vec![]);
    ctx.set_transform_layer(second.layer_id, transform);
    let third = pass(&ctx, vec![]);
    assert_eq!(third.offset, Vec2::ZERO);

    // Hover the scroll area, in global (window) space:
    let hover_global = transform * third.inner_rect.center();
    pass(&ctx, vec![Event::PointerMoved(hover_global)]);

    // A 6 point wheel delta is small enough to be applied without smoothing.
    let wheel = |delta: Vec2| Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta,
        phase: TouchPhase::Move,
        source: MouseWheelSource::Wheel,
        modifiers: Modifiers::NONE,
    };
    let scrolled = pass(&ctx, vec![wheel(vec2(0.0, -6.0))]);

    // The content is in the layer's space, so 6 global points are 3 layer points:
    assert!(
        (scrolled.offset.y - 3.0).abs() < 0.5,
        "scrolling 6 global points on a 2x layer should scroll 3 points, but scrolled {}",
        scrolled.offset.y
    );
    assert_eq!(scrolled.offset.x, 0.0);
}
