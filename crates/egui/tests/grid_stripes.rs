//! Regression test for <https://github.com/emilk/egui/issues/3928>.

use egui::{Color32, Context, Margin, RawInput, Rect, Shape};

/// The union of all the background rectangles painted for the striped rows.
fn stripe_rect(output: &egui::FullOutput, color: Color32) -> Rect {
    let mut rect = Rect::NOTHING;
    for clipped_shape in &output.shapes {
        if let Shape::Rect(rect_shape) = &clipped_shape.shape {
            if rect_shape.fill == color {
                rect = rect.union(rect_shape.rect);
            }
        }
    }
    rect
}

/// A striped `Grid` with a fixed number of columns stretches its last column to
/// the end of the ui, so the stripe must cover that whole row, not just the
/// width of the contents.
#[test]
fn striped_grid_with_num_columns_covers_the_whole_row() {
    let ctx = Context::default();
    let margin = Margin::same(4);
    let ui_width = 300.0;
    let mut stripe = Rect::NOTHING;
    for _ in 0..3 {
        let output = ctx.run_ui(RawInput::default(), |ui| {
            ui.set_width(ui_width);
            egui::Grid::new("grid")
                .num_columns(2)
                .striped(true)
                .cell_margin(margin)
                .show(ui, |ui| {
                    ui.label("a");
                    ui.label("b");
                    ui.end_row();
                    ui.label("c");
                    ui.label("d");
                    ui.end_row();
                });
        });
        stripe = stripe_rect(&output, egui::Style::default().visuals.grid_stripe_fill());
        output.drop_without_applying_deltas();
    }

    // The stripe covers the contents of the row, plus a couple of pixels on each side:
    assert!(
        stripe.right() >= ui_width - f32::from(margin.right) - 1.0,
        "the stripe {stripe:?} does not reach the end of the row"
    );
    assert!(
        stripe.left() <= f32::from(margin.left) + 1.0,
        "the stripe {stripe:?} does not start at the start of the row"
    );
}
