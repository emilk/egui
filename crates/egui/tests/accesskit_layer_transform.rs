//! AccessKit node bounds must be in the same coordinate space as the rest of the tree.

use egui::{
    Context, Id, LayerId, Order, RawInput, Rect, UiBuilder, emath::TSTransform, pos2, vec2,
};

/// Run one pass with a button on a layer transformed by `to_global`.
///
/// Returns the button's rectangle in layer space and its bounds in the AccessKit tree.
fn button_bounds(to_global: TSTransform) -> (Rect, accesskit::Rect) {
    let ctx = Context::default();
    ctx.enable_accesskit();

    let layer_id = LayerId::new(Order::Middle, Id::unique("transformed_layer"));
    ctx.set_transform_layer(layer_id, to_global);

    let input = || RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(800.0, 600.0))),
        ..Default::default()
    };

    let mut widget_rect = Rect::NOTHING;
    let mut run = |ctx: &Context| {
        let mut output = ctx.run_ui(input(), |ui| {
            ui.scope_builder(
                UiBuilder::new()
                    .layer_id(layer_id)
                    .max_rect(Rect::from_min_size(pos2(0.0, 0.0), vec2(200.0, 100.0))),
                |ui| {
                    widget_rect = ui.button("A button").rect;
                },
            );
        });
        output.textures_delta.clear();
        output
    };

    // The first pass can be a sizing/invisible pass for some containers; measure the second.
    run(&ctx);
    let output = run(&ctx);

    let update = output
        .platform_output
        .accesskit_update
        .expect("AccessKit should produce a tree update");
    let button = &update
        .nodes
        .iter()
        .find(|(_, node)| node.label() == Some("A button"))
        .expect("the button should be in the AccessKit tree")
        .1;
    let bounds = button.bounds().expect("the button should have bounds");

    (widget_rect, bounds)
}

#[test]
fn accesskit_bounds_follow_the_layer_transform() {
    // A layer scaled by 2 and moved by (100, 50):
    let to_global = TSTransform::new(vec2(100.0, 50.0), 2.0);
    let (widget_rect, bounds) = button_bounds(to_global);

    let expected = to_global * widget_rect;
    let expected = accesskit::Rect {
        x0: expected.min.x.into(),
        y0: expected.min.y.into(),
        x1: expected.max.x.into(),
        y1: expected.max.y.into(),
    };
    assert_eq!(
        bounds, expected,
        "AccessKit bounds should be in global space, like the rest of the tree"
    );
}
