//! An `Area` lives in its layer's coordinate system, but the screen (and
//! `Context::content_rect`) is in global coordinates. Constraints must be
//! converted between the two, or they are applied at the wrong place.

use egui::{
    Area, Context, Event, Id, LayerId, Order, Pos2, RawInput, Rect, emath::TSTransform, pos2, vec2,
};

fn screen() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))
}

/// Run `frames` frames with a fixed layer transform and area position.
/// Returns the area response rect and whether it contained the pointer on the last frame.
fn run_frames(
    ctx: &Context,
    layer: LayerId,
    to_global: TSTransform,
    pos: Pos2,
    pointer: Option<Pos2>,
    constrain: bool,
    frames: usize,
) -> (Rect, bool) {
    let mut rect = Rect::NOTHING;
    let mut contains_pointer = false;
    for frame in 0..frames {
        let events = match (frame, pointer) {
            (0, Some(pos)) => vec![Event::PointerMoved(pos)],
            _ => vec![],
        };
        let input = RawInput {
            screen_rect: Some(screen()),
            events,
            ..Default::default()
        };
        let mut output = ctx.run_ui(input, |ui| {
            ui.ctx().set_transform_layer(layer, to_global);
            let response = Area::new(layer.id)
                .order(layer.order)
                .constrain(constrain)
                .fixed_pos(pos)
                .show(ui.ctx(), |ui| {
                    ui.label("area");
                })
                .response;
            rect = response.rect;
            contains_pointer = response.contains_pointer();
        });
        output.textures_delta.clear();
    }
    (rect, contains_pointer)
}

/// The layer is shrunk by two: layer coordinates 1700.. are at screen 850..,
/// outside the 800 point wide screen. The area must be constrained to the
/// *screen* edge, at layer coordinate 1600, not at layer coordinate 800.
#[test]
fn area_on_a_shrunk_layer_is_constrained_to_the_screen() {
    let ctx = Context::default();
    let layer = LayerId::new(Order::Middle, Id::unique("area"));
    let to_global = TSTransform::from_scaling(0.5);

    let (layer_rect, _) = run_frames(&ctx, layer, to_global, pos2(1700.0, 100.0), None, true, 4);
    let global_rect = to_global * layer_rect;

    assert_eq!(
        global_rect.right(),
        screen().right(),
        "area should sit on the screen's right edge; layer rect {layer_rect:?}, global rect {global_rect:?}"
    );
}

/// On a shrunk layer the area is visible at screen (750.., 50..), but its
/// layer rect is numerically outside the screen rect. It must still be
/// interactive where it is visible.
#[test]
fn area_on_a_shrunk_layer_is_interactive_where_visible() {
    let ctx = Context::default();
    let layer = LayerId::new(Order::Middle, Id::unique("area"));
    let to_global = TSTransform::from_scaling(0.5);
    let layer_pos = pos2(1500.0, 100.0);
    let pointer = to_global * (layer_pos + vec2(10.0, 10.0));

    let (layer_rect, contains_pointer) =
        run_frames(&ctx, layer, to_global, layer_pos, Some(pointer), false, 4);

    assert!(
        (to_global * layer_rect).contains(pointer),
        "test setup: pointer should be over the area on screen; layer rect {layer_rect:?}"
    );
    assert!(
        contains_pointer,
        "area should contain the pointer where it is visible on screen"
    );
}
