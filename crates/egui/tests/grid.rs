//! Regression tests for [`egui::Grid`].

use egui::{Align, Context, Grid, Layout, Pos2, RawInput, Rect, Ui, vec2};

fn run_frame(ctx: &Context, screen: Rect, mut add_contents: impl FnMut(&mut Ui)) {
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(screen),
            ..Default::default()
        },
        |ui| add_contents(ui),
    );
    output.textures_delta.clear();
}

/// Lay out a two-row grid inside `layout` and return the rect of each cell.
fn grid_cell_rects(ctx: &Context, screen: Rect, layout: Layout) -> Vec<Rect> {
    let mut cell_rects = Vec::new();

    // The grid needs a pass to measure its rows before it can place them.
    for _ in 0..3 {
        cell_rects.clear();
        run_frame(ctx, screen, |ui| {
            ui.with_layout(layout, |ui| {
                Grid::new("grid").num_columns(1).show(ui, |ui| {
                    for _ in 0..2 {
                        cell_rects.push(ui.allocate_space(vec2(50.0, 20.0)).1);
                        ui.end_row();
                    }
                });
            });
        });
    }

    cell_rects
}

/// `Grid` lays its rows out top-down. In a bottom-up layout the rows must still stay
/// inside the available space instead of growing down past the bottom of it.
#[test]
fn grid_in_bottom_up_layout_stays_inside() {
    let ctx = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));

    let cell_rects = grid_cell_rects(&ctx, screen, Layout::bottom_up(Align::LEFT));

    assert_eq!(cell_rects.len(), 2);
    for (i, rect) in cell_rects.iter().enumerate() {
        assert!(
            screen.contains_rect(*rect),
            "row {i} at {rect:?} is outside the screen {screen:?}"
        );
    }
    assert!(
        cell_rects[0].top() < cell_rects[1].top(),
        "rows should keep their top-down order, got {cell_rects:?}"
    );
}

/// A top-down layout is the normal case, and must keep working as before.
#[test]
fn grid_in_top_down_layout_is_laid_out_top_down() {
    let ctx = Context::default();
    let screen = Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0));

    let cell_rects = grid_cell_rects(&ctx, screen, Layout::top_down(Align::LEFT));

    assert_eq!(cell_rects.len(), 2);
    assert!(
        cell_rects[0].top() < cell_rects[1].top(),
        "rows should be laid out top-down, got {cell_rects:?}"
    );
    assert!(
        screen.contains_rect(cell_rects[1]),
        "rows should stay on screen, got {cell_rects:?}"
    );
}
