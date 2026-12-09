//! Regression test for `Response::clicked_elsewhere` on transformed layers.

use egui::{
    Context, Event, LayerId, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2,
    emath::TSTransform, pos2, vec2,
};

fn pointer_frame(pos: Pos2, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        },
    ]
}

#[test]
fn clicked_elsewhere_is_in_global_space_on_transformed_layers() {
    let ctx = Context::default();

    // Scale the background layer down to half size:
    // a widget at layer-space (x,y) is painted at global (x/2, y/2).
    let to_global = TSTransform::from_scaling(0.5);
    ctx.set_transform_layer(LayerId::background(), to_global);

    let run = |events: Vec<Event>| -> (Rect, Option<bool>) {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            ..Default::default()
        };
        let mut widget_rect = Rect::NOTHING;
        let mut clicked_elsewhere = None;
        let output = ctx.run_ui(input, |ui| {
            let response = ui.add_sized(Vec2::new(100.0, 30.0), egui::Button::new(""));
            widget_rect = response.rect;
            clicked_elsewhere = Some(response.clicked_elsewhere());
        });
        output.drop_without_applying_deltas();
        (widget_rect, clicked_elsewhere)
    };

    let (widget_rect, _) = run(vec![]);

    // A point inside the widget's layer-space rect…
    let click_pos = pos2(widget_rect.max.x - 10.0, widget_rect.center().y);
    assert!(
        widget_rect.contains(click_pos),
        "test setup: {click_pos:?} should be inside the layer-space widget rect {widget_rect:?}"
    );
    // …but outside where the widget is actually painted, since the layer is scaled to half:
    assert!(
        !(to_global * widget_rect).contains(click_pos),
        "test setup: {click_pos:?} should be outside the painted widget rect"
    );

    run(pointer_frame(click_pos, true));
    let (_, clicked_elsewhere) = run(pointer_frame(click_pos, false));

    assert_eq!(
        clicked_elsewhere,
        Some(true),
        "a click outside the painted widget is a click elsewhere, even on a transformed layer"
    );
}
