//! Snapshot tests for where a [`Panel`] puts its separator line, and how much room it reserves.
//!
//! Going outwards from the panel contents, the order is:
//!
//! contents | `Frame::inner_margin` | `Frame::stroke` | `Frame::outer_margin` | separator line
//!
//! The panel reserves room for the line beyond the configured outer margin.
//! A panel that opted out of the separator line must not reserve that room,
//! or it ends up with a permanently visible gap along that edge — even though it is `resizable` and
//! may still show a line while hovered or dragged.
//!
//! The snapshots span `show_separator_line` on/off × resize handle hovered/not. The panel uses a
//! garish frame outline and separator colors so both are unmistakable, and its only content is a
//! [`egui::SelectableLabel`] vertically centered in the panel: if the panel reserves room it
//! shouldn't, the label drifts off center.

use egui::{Color32, CornerRadius, Frame, Margin, Panel, Pos2, Stroke, Vec2};
use egui_kittest::{Harness, SnapshotResults};

/// [`Frame::fill`] of the test panel.
const FILL: Color32 = Color32::from_rgb(20, 20, 40);

/// [`Frame::stroke`] color of the test panel.
const OUTLINE: Color32 = Color32::from_rgb(255, 0, 255);

/// The dim, always-visible separator line (`noninteractive.bg_stroke`).
const SEPARATOR: Color32 = Color32::from_rgb(0, 255, 0);

/// The bright separator line shown while the resize handle is hovered (`hovered.fg_stroke`).
const HOVERED_SEPARATOR: Color32 = Color32::from_rgb(255, 255, 0);

const PANEL_ID: &str = "test_panel";

fn build_harness(
    show_separator_line: bool,
    margin: i8,
    outline: Color32,
    hover_width: f32,
) -> Harness<'static> {
    let mut harness = Harness::builder()
        .with_size(Vec2::new(200.0, 120.0))
        // So the thin lines are legible to a human reviewing the snapshots:
        .with_pixels_per_point(2.0)
        .build_ui(move |ui| {
            // Loud, distinguishable colors, so we can tell the separator line, the frame outline
            // and the frame fill apart.
            let widgets = &mut ui.visuals_mut().widgets;
            widgets.noninteractive.bg_stroke = Stroke::new(1.0, SEPARATOR);
            widgets.hovered.fg_stroke = Stroke::new(hover_width, HOVERED_SEPARATOR);

            let frame = Frame::new()
                .fill(FILL)
                .stroke(Stroke::new(2.0, outline))
                .corner_radius(CornerRadius::ZERO)
                .inner_margin(Margin::same(4))
                .outer_margin(Margin::same(margin));

            Panel::top(PANEL_ID)
                .frame(frame)
                .resizable(true)
                .default_size(60.0)
                .show_separator_line(show_separator_line)
                .show(ui, |ui| {
                    // Vertically centered in whatever room the panel gave us.
                    ui.horizontal_centered(|ui| {
                        let _ = ui.selectable_label(true, "Centered");
                    });
                });

            egui::CentralPanel::default()
                .frame(Frame::default().fill(Color32::GRAY))
                .show(ui, |ui| {
                    ui.label("CentralPanel");
                });
        });
    harness.run();
    harness
}

fn hover_resize_handle(harness: &mut Harness<'_>) {
    let outer = egui::PanelState::load(&harness.ctx, harness.ui_id().with(PANEL_ID))
        .expect("PanelState should be persisted after the first frame")
        .outer_rect;

    // Hover just _inside_ the panel's inner edge, but still well within the resize grab radius:
    // the `CentralPanel` and its label start exactly at that edge, and would otherwise take the
    // hover from the resize handle.
    harness.hover_at(Pos2::new(outer.center().x, outer.bottom() - 1.0));
    harness.run();
}

#[test]
fn separator_line_matrix() {
    let mut results = SnapshotResults::new();

    for show_separator_line in [false, true] {
        let suffix = if show_separator_line { "on" } else { "off" };

        // Not hovered: the line is dim (`show_separator_line`) or absent.
        let mut harness = build_harness(show_separator_line, 2, OUTLINE, 1.0);
        results.add(harness.try_snapshot(format!("panel_separator_line/separator_{suffix}_idle")));

        // Hovered: a `resizable` panel shows a bright line regardless of `show_separator_line`,
        // and must not shift its contents to make room for it.
        let mut harness = build_harness(show_separator_line, 2, OUTLINE, 1.0);
        hover_resize_handle(&mut harness);
        results
            .add(harness.try_snapshot(format!("panel_separator_line/separator_{suffix}_hovered")));
    }
}

#[test]
fn resize_highlight_fits_between_outline_and_panel_edge() {
    for (show_line, margin, outline, expected_width) in [
        (true, 0, OUTLINE, Some(1.0)), // Only the reserved space.
        (false, 1, OUTLINE, Some(1.0)),
        (false, 3, OUTLINE, Some(2.0)),
        (false, 0, OUTLINE, None),
        (false, 0, Color32::TRANSPARENT, Some(2.0)),
    ] {
        let mut harness = build_harness(show_line, margin, outline, 2.0);
        hover_resize_handle(&mut harness);
        let output = harness.output();
        assert_eq!(
            output.platform_output.cursor_icon,
            egui::CursorIcon::ResizeVertical
        );

        // Inspect the shape itself: the central panel could hide an overhanging line.
        let line = output.shapes.iter().find_map(|s| match &s.shape {
            egui::Shape::LineSegment { points, stroke } if stroke.color == HOVERED_SEPARATOR => {
                Some((points[0].y, stroke.width))
            }
            _ => None,
        });
        let edge = egui::PanelState::load(&harness.ctx, harness.ui_id().with(PANEL_ID))
            .unwrap()
            .outer_rect
            .bottom();
        assert_eq!(
            line,
            expected_width.map(|width| (edge - width * 0.5, width))
        );
    }
}
