//! Regression tests for resizing [`egui::Window`]s.

use egui::{
    Align2, Context, Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, Vec2, Window, pos2,
    vec2,
};

fn screen_rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))
}

/// Run one frame showing a window, and return the window rect.
fn run_frame(
    ctx: &Context,
    events: Vec<Event>,
    window: impl Fn(Window<'static>) -> Window<'static>,
) -> Rect {
    let input = RawInput {
        screen_rect: Some(screen_rect()),
        events,
        ..Default::default()
    };
    let mut rect = None;
    let mut output = ctx.run_ui(input, |ui| {
        rect = window(Window::new("Window").id(Id::unique("window")))
            .show(ui.ctx(), |ui| {
                ui.label("Hello");
            })
            .map(|response| response.response.rect);
    });
    output.textures_delta.clear();
    rect.expect("The window was not shown")
}

/// Press at `from`, drag by `by`, and release.
fn drag(ctx: &Context, from: Pos2, by: Vec2, window: impl Fn(Window<'static>) -> Window<'static>) {
    let button = |pos, pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    run_frame(ctx, vec![Event::PointerMoved(from)], &window);
    run_frame(ctx, vec![button(from, true)], &window);
    run_frame(
        ctx,
        vec![Event::PointerMoved(from.lerp(from + by, 0.5))],
        &window,
    );
    run_frame(ctx, vec![Event::PointerMoved(from + by)], &window);
    run_frame(ctx, vec![button(from + by, false)], &window);
    run_frame(ctx, vec![], &window);
}

/// The pivot is the point of the window that stays put, so the resize handles
/// must be on the other sides: with a `RIGHT_TOP` pivot the left and bottom
/// edges are resizable, and the right and top edges are not.
#[test]
fn resize_handles_are_on_the_unpinned_sides() {
    let ctx = Context::default();
    let config = |window: Window<'static>| {
        window
            .default_pos([400.0, 300.0])
            .movable(false)
            .pivot(Align2::RIGHT_TOP)
            .default_size([200.0, 140.0])
    };

    for _ in 0..3 {
        run_frame(&ctx, vec![], config);
    }
    let rect = run_frame(&ctx, vec![], config);
    assert_eq!(rect.right_top(), pos2(400.0, 300.0));

    // The right edge is pinned by the pivot, so dragging it must do nothing:
    drag(
        &ctx,
        pos2(rect.right() - 0.5, rect.center().y),
        vec2(60.0, 0.0),
        config,
    );
    let after_right = run_frame(&ctx, vec![], config);
    assert_eq!(
        after_right, rect,
        "dragging the pinned right edge must not move or resize the window"
    );

    // …while the left edge must resize, keeping the pinned right edge fixed:
    drag(
        &ctx,
        pos2(rect.left() + 0.5, rect.center().y),
        vec2(-60.0, 0.0),
        config,
    );
    let after_left = run_frame(&ctx, vec![], config);
    assert_eq!(
        after_left.right(),
        rect.right(),
        "resizing from the left must keep the pinned right edge fixed"
    );
    assert_eq!(
        after_left.width(),
        rect.width() + 60.0,
        "dragging the left edge outwards must widen the window"
    );
}
