//! A `Scene` nested inside another `Scene` must compose the layer transforms.

use egui::{Color32, Context, Pos2, RawInput, Rect, Scene, UiBuilder, epaint::Shape, pos2, vec2};

/// Paint a `10 x 10` rect at `(20, 20)` in the innermost scene and return where it ended up.
fn painted_rect(nested: bool) -> Option<Rect> {
    let ctx = Context::default();
    let mut outer_scene_rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(100.0, 100.0));
    let mut inner_scene_rect = Rect::from_min_size(Pos2::ZERO, vec2(1000.0, 1000.0));

    let mut painted = None;
    for _ in 0..2 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            let outer_rect = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 100.0));
            ui.scope_builder(UiBuilder::new().max_rect(outer_rect), |ui| {
                Scene::new().show(ui, &mut outer_scene_rect, |ui| {
                    let paint = |ui: &mut egui::Ui| {
                        let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(10.0, 10.0));
                        ui.painter().rect_filled(rect, 0.0, Color32::RED);
                    };
                    if nested {
                        Scene::new().show(ui, &mut inner_scene_rect, paint);
                    } else {
                        paint(ui);
                    }
                });
            });
        });
        output.textures_delta.clear();
        painted = output
            .shapes
            .iter()
            .find_map(|clipped| match &clipped.shape {
                Shape::Rect(rect_shape) if rect_shape.fill == Color32::RED => Some(rect_shape.rect),
                _ => None,
            });
    }
    painted
}

#[test]
fn nested_scenes_compose_their_layer_transforms() {
    let expected = Some(Rect::from_min_size(pos2(10.0, 10.0), vec2(10.0, 10.0)));

    // The outer scene is panned by (-10, -10): its 100x100 view rect shows the scene
    // coordinates (10, 10)..(110, 110) at the screen rect (0, 0)..(100, 100).
    // The inner scene has an identity transform of its own.
    assert_eq!(painted_rect(false), expected, "outer scene only");

    // The inner scene must inherit the outer scene's transform:
    assert_eq!(
        painted_rect(true),
        expected,
        "outer scene with a nested scene"
    );
}
