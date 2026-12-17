//! Regression test for <https://github.com/emilk/egui/issues/7054>:
//! a `Window` opened near the bottom of the screen must not be pushed up by the
//! sizing pass, which would leave a gap between the window and the screen edge.

use egui::{Context, Pos2, RawInput, Rect, Window, pos2, vec2};

/// Run one frame with a `Window` at `default_pos`, returning the window rect.
fn run_frame(ctx: &Context, default_pos: Pos2) -> Rect {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
        ..Default::default()
    };
    let mut rect = None;
    let mut output = ctx.run_ui(input, |ui| {
        let response = Window::new("Window")
            .default_pos(default_pos)
            .show(ui.ctx(), |ui| {
                ui.label("Hello");
            })
            .expect("window should be open");
        rect = Some(response.response.rect);
    });
    output.textures_delta.clear();
    rect.expect("the window was not shown")
}

/// The sizing pass guesses a large default size. It must not persist a
/// constrained position: the window would stay pushed up even after its real,
/// smaller size is known, leaving a gap at the bottom of the screen.
#[test]
fn window_default_pos_near_bottom_stays_flush_with_bottom() {
    let ctx = Context::default();
    let default_pos = pos2(100.0, 590.0);

    // First frames include the sizing pass; later frames use the real size.
    for _ in 0..4 {
        run_frame(&ctx, default_pos);
    }
    let rect = run_frame(&ctx, default_pos);

    assert_eq!(
        rect.bottom(),
        600.0,
        "window should sit flush against the bottom of the screen, got {rect:?}"
    );
}
