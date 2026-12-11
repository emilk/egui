//! A panel must keep its own size when the parent temporarily shrinks.

use egui::{Context, Event, Panel, PointerButton, Pos2, RawInput, Rect, Vec2, vec2};

/// Run one pass with a left panel that fills whatever space it is given,
/// and return the rendered panel width.
fn pass(ctx: &Context, screen_size: Vec2, events: Vec<Event>) -> f32 {
    let mut width = None;
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, screen_size)),
            events,
            ..Default::default()
        },
        |ui| {
            width = Some(
                Panel::left("panel")
                    .default_size(200.0)
                    .show(ui, |ui| {
                        ui.take_available_space();
                    })
                    .response
                    .rect
                    .width(),
            );
        },
    );
    output.textures_delta.clear(); // No renderer here to consume the font atlas.
    width.expect("the panel was shown")
}

/// When the window shrinks below the panel size the panel follows,
/// but it must not remember that temporary size once the window grows again.
#[test]
fn panel_size_survives_a_temporarily_small_window() {
    let ctx = Context::default();

    assert_eq!(pass(&ctx, vec2(500.0, 300.0), vec![]), 200.0);
    assert_eq!(pass(&ctx, vec2(500.0, 300.0), vec![]), 200.0);

    // The window shrinks below the panel size: the panel must follow…
    assert_eq!(pass(&ctx, vec2(150.0, 300.0), vec![]), 150.0);

    // …but must not remember that temporary size when the window grows again.
    assert_eq!(pass(&ctx, vec2(500.0, 300.0), vec![]), 200.0);
}

/// The same holds for a size the user picked by dragging the resize handle.
#[test]
fn dragged_panel_size_survives_a_temporarily_small_window() {
    let ctx = Context::default();
    let screen = vec2(500.0, 300.0);

    assert_eq!(pass(&ctx, screen, vec![]), 200.0);
    let resize_edge = Pos2::new(200.0, 150.0);
    let dragged_to = Pos2::new(180.0, 150.0);

    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };
    pass(
        &ctx,
        screen,
        vec![Event::PointerMoved(resize_edge), button(resize_edge, true)],
    );
    pass(&ctx, screen, vec![Event::PointerMoved(dragged_to)]);
    pass(&ctx, screen, vec![button(dragged_to, false)]);
    assert_eq!(pass(&ctx, screen, vec![]), 180.0);

    // The window shrinks below the dragged size: the panel must follow…
    assert_eq!(pass(&ctx, vec2(150.0, 300.0), vec![]), 150.0);

    // …but the dragged size must come back when the window grows again.
    assert_eq!(pass(&ctx, screen, vec![]), 180.0);
}
