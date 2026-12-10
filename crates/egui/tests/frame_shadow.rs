//! Regression tests for [`Frame`] painting.

use egui::{Color32, Context, Frame, RawInput, Rect, Shadow, Shape, epaint::RectShape, pos2, vec2};

fn clip_rect() -> Rect {
    Rect::from_min_max(pos2(0.0, 0.0), pos2(100.0, 100.0))
}

fn rect_shapes(output: &egui::FullOutput) -> Vec<RectShape> {
    fn walk(shape: &Shape, out: &mut Vec<RectShape>) {
        match shape {
            Shape::Rect(rect_shape) => out.push(rect_shape.clone()),
            Shape::Vec(shapes) => shapes.iter().for_each(|shape| walk(shape, out)),
            _ => {}
        }
    }
    let mut out = vec![];
    for clipped_shape in &output.shapes {
        walk(&clipped_shape.shape, &mut out);
    }
    out
}

/// Show a 20×20 frame content in a Ui clipped to [`clip_rect`],
/// with the content pushed `offset` points down.
fn show_frame(frame: Frame, offset: f32) -> Vec<RectShape> {
    let ctx = Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());
    let input = RawInput {
        screen_rect: Some(Rect::from_min_max(pos2(0.0, 0.0), pos2(1000.0, 1000.0))),
        ..Default::default()
    };
    let output = ctx.run_ui(input, |ui| {
        ui.set_clip_rect(clip_rect());
        ui.add_space(offset);
        frame.show(ui, |ui| {
            ui.allocate_space(vec2(20.0, 20.0));
        });
    });
    let shapes = rect_shapes(&output);
    output.drop_without_applying_deltas();
    shapes
}

/// A frame whose body is outside the clip rect must still paint its shadow
/// if the shadow reaches into the visible area.
#[test]
fn paints_shadow_when_only_the_shadow_is_visible() {
    let shadow_color = Color32::GREEN;
    let frame = Frame::NONE.fill(Color32::RED).shadow(Shadow {
        offset: [0, -60],
        blur: 0,
        spread: 0,
        color: shadow_color,
    });

    // The frame body is at y ≈ 150..170, below the 100 point tall clip rect,
    // but the shadow is offset 60 points up, so part of it is visible.
    let shapes = show_frame(frame, 150.0);

    let shadow = shapes
        .iter()
        .find(|shape| shape.fill == shadow_color)
        .expect("the shadow should be painted");
    assert!(
        shadow.rect.intersects(clip_rect()),
        "shadow {:?} should intersect the clip rect {:?}",
        shadow.rect,
        clip_rect()
    );

    let body = shapes
        .iter()
        .find(|shape| shape.fill == Color32::RED)
        .expect("the frame body should be painted");
    assert!(
        !body.rect.intersects(clip_rect()),
        "the test expects the frame body to be outside the clip rect, but it is at {:?}",
        body.rect
    );
}

/// Nothing should be painted when neither the frame nor its shadow is visible.
#[test]
fn paints_nothing_when_frame_and_shadow_are_invisible() {
    let frame = Frame::NONE.fill(Color32::RED).shadow(Shadow {
        offset: [0, 60],
        blur: 0,
        spread: 0,
        color: Color32::GREEN,
    });

    let shapes = show_frame(frame, 150.0);
    assert!(
        shapes.is_empty(),
        "expected nothing to be painted, got {shapes:?}"
    );
}
