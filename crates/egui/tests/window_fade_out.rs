//! The `Window::fade_out` animation must not keep a closed window visible.

use egui::{Context, Id, RawInput, Window};

/// Show the window once and return whether it is still visible.
fn show(ctx: &Context, open: &mut bool, fade_out: bool) -> bool {
    let mut shown = false;
    let output = ctx.run_ui(RawInput::default(), |ui| {
        shown = Window::new("Window")
            .id(Id::unique("window-fade-out"))
            .open(open)
            .fade_out(fade_out)
            .show(ui.ctx(), |ui| {
                ui.label("Hello");
            })
            .is_some();
    });
    output.drop_without_applying_deltas();
    shown
}

#[test]
fn fade_out_false_hides_the_window_immediately() {
    let ctx = Context::default();
    let mut open = true;
    for _ in 0..3 {
        assert!(
            show(&ctx, &mut open, false),
            "window should be shown while open"
        );
    }

    open = false;
    assert!(
        !show(&ctx, &mut open, false),
        "fade_out(false) should hide the window immediately"
    );
}

#[test]
fn fade_out_true_animates_before_hiding() {
    let ctx = Context::default();
    let mut open = true;
    for _ in 0..3 {
        assert!(show(&ctx, &mut open, true));
    }

    open = false;
    assert!(
        show(&ctx, &mut open, true),
        "the default fade-out should animate before the window is hidden"
    );
}
