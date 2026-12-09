//! Regression test: `TextEdit` text run nodes must report bounds in global space.
//!
//! AccessKit bounds are in the coordinate space of the nearest ancestor with a
//! transform. egui only sets a transform on the root node, so text runs on a
//! transformed layer have to apply the layer transform themselves.

use egui::{Context, Id, LayerId, Order, RawInput, TextEdit, UiBuilder, vec2};

/// The bounds of the first text run node produced by a single-line `TextEdit`
/// on `layer_id`.
fn text_run_bounds(ctx: &Context, layer_id: LayerId, text: &mut String) -> accesskit::Rect {
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.scope_builder(UiBuilder::new().layer_id(layer_id), |ui| {
            ui.add(TextEdit::singleline(text));
        });
    });

    let update = output
        .platform_output
        .accesskit_update
        .take()
        .expect("AccessKit is enabled, so there should be a tree update");
    output.drop_without_applying_deltas();

    update
        .nodes
        .iter()
        .find_map(|(_, node)| {
            (node.role() == accesskit::Role::TextRun)
                .then(|| node.bounds())
                .flatten()
        })
        .expect("the TextEdit should produce a text run node with bounds")
}

#[test]
fn text_edit_text_run_bounds_are_in_global_space() {
    let ctx = Context::default();
    ctx.enable_accesskit();

    let layer_id = LayerId::new(Order::Middle, Id::unique("text_edit_layer"));
    let mut text = String::from("Hello");

    let before = text_run_bounds(&ctx, layer_id, &mut text);

    let offset = vec2(100.0, 50.0);
    ctx.set_transform_layer(layer_id, emath::TSTransform::from_translation(offset));
    let after = text_run_bounds(&ctx, layer_id, &mut text);

    let moved = vec2(
        after.x0 as f32 - before.x0 as f32,
        after.y0 as f32 - before.y0 as f32,
    );
    assert!(
        (moved - offset).length() < 0.01,
        "TextRun bounds should follow the layer transform, but moved by {moved:?} \
         instead of {offset:?} (before={before:?}, after={after:?})"
    );
}
