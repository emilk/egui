//! Regression test for the slide animation of [`egui::Panel::show_switched`].

use egui::{Context, Panel, Pos2, RawInput, Rect, Ui, vec2};

/// Run one frame on a fixed screen, advancing the clock so animations progress.
fn run_frame(ctx: &Context, time: f64, mut show: impl FnMut(&mut Ui)) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 150.0))),
        time: Some(time),
        predicted_dt: 1.0 / 60.0,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| show(ui));
    output.textures_delta.clear();
}

/// The `show_switched` slide interpolates between the sizes the two panels
/// actually render at.
///
/// The expanded panel is configured taller than the available space, so it
/// renders clamped to the parent's height. The slide must interpolate toward
/// that clamped size: using the unclamped size makes the visible size
/// undershoot the collapsed panel at the start of the animation, so the panel
/// jumps backwards before growing.
#[test]
fn switched_slide_never_undershoots_the_collapsed_size() {
    const COLLAPSED_SIZE: f32 = 100.0;
    const SCREEN_HEIGHT: f32 = 150.0;

    let ctx = Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.25);
    let mut is_expanded = false;

    let frame = |time: f64, is_expanded: &mut bool| {
        let mut reserved = 0.0;
        run_frame(&ctx, time, |ui| {
            Panel::show_switched(
                ui,
                is_expanded,
                Panel::bottom("collapsed")
                    .resizable(true)
                    .exact_size(COLLAPSED_SIZE),
                Panel::bottom("expanded")
                    .resizable(true)
                    .default_size(400.0)
                    .min_size(COLLAPSED_SIZE),
                |ui, _| ui.take_available_space(),
            );
            reserved = SCREEN_HEIGHT - ui.available_rect_before_wrap().max.y;
        });
        reserved
    };

    let mut time = 0.0;
    let mut reserved = vec![];

    // Settle the collapsed panel.
    for _ in 0..3 {
        time += 1.0 / 60.0;
        reserved.push(frame(time, &mut is_expanded));
    }

    // Open it.
    is_expanded = true;
    for _ in 0..25 {
        time += 1.0 / 60.0;
        reserved.push(frame(time, &mut is_expanded));
    }

    assert!(
        reserved.windows(2).all(|w| w[0] <= w[1] + 0.01),
        "the space the panel reserves should only grow while opening: {reserved:?}"
    );
    assert!(
        reserved.iter().all(|r| COLLAPSED_SIZE - 0.01 <= *r),
        "the reserved space should never dip below the collapsed size: {reserved:?}"
    );
}
