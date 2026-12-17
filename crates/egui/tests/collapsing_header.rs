//! Regression tests for [`egui::CollapsingHeader`].

use egui::{CollapsingHeader, Context, RawInput, Rect, vec2};

/// Returns `(header width, available width)`.
fn header_width(show_background: bool, collapsing_header_frame: bool) -> (f32, f32) {
    let ctx = Context::default();
    let mut available = 0.0;
    let mut width = 0.0;

    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(egui::Pos2::ZERO, vec2(300.0, 200.0))),
            ..Default::default()
        },
        |ui| {
            ui.visuals_mut().collapsing_header_frame = collapsing_header_frame;
            available = ui.available_width();
            width = CollapsingHeader::new("Header")
                .show_background(show_background)
                .show(ui, |ui| {
                    ui.label("Body");
                })
                .header_response
                .rect
                .width();
        },
    );
    output.textures_delta.clear();

    (width, available)
}

/// `show_background` should span the full width, just like the global
/// `Visuals::collapsing_header_frame` style.
#[test]
fn show_background_extends_header_to_full_width() {
    let (width, available) = header_width(true, false);
    assert!(
        (width - available).abs() < 0.5,
        "show_background header should span the available width ({width} of {available})"
    );
}

#[test]
fn show_background_matches_collapsing_header_frame() {
    let (with_background, _) = header_width(true, false);
    let (with_frame, _) = header_width(false, true);
    assert!(
        (with_background - with_frame).abs() < 0.5,
        "show_background ({with_background}) should match collapsing_header_frame ({with_frame})"
    );
}

#[test]
fn plain_header_stays_content_sized() {
    let (width, available) = header_width(false, false);
    assert!(
        width < available - 0.5,
        "header without background should stay content sized ({width} of {available})"
    );
}
