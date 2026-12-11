//! Regression tests for [`egui::Ui::columns`] inside parent layouts whose
//! cursor is infinite along the main axis.

use egui::{Align, Context, Layout, Rect, UiBuilder, Vec2, pos2};

/// Adds two columns to a child `Ui` with the given layout, returning the
/// allocated rects and the final `min_rect` of the child.
fn columns_in_layout(parent_layout: Layout) -> (Vec<Rect>, Rect) {
    let ctx = Context::default();
    ctx.set_pixels_per_point(1.0);

    let max_rect = Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(100.0, 100.0));
    let mut column_rects = Vec::new();
    let mut min_rect = Rect::NOTHING;

    let mut output = ctx.run_ui(Default::default(), |ui| {
        let mut parent = ui.new_child(UiBuilder::new().max_rect(max_rect).layout(parent_layout));
        parent.columns(2, |columns| {
            for column in columns {
                let (_, rect) = column.allocate_space(Vec2::new(10.0, 10.0));
                column_rects.push(rect);
            }
        });
        min_rect = parent.min_rect();
    });
    output.textures_delta.clear();

    (column_rects, min_rect)
}

/// In a right-to-left layout the cursor is infinite to the left,
/// but the columns must still start at the left of the layout.
#[test]
fn columns_in_right_to_left_layout_are_finite() {
    let (column_rects, min_rect) = columns_in_layout(Layout::right_to_left(Align::TOP));

    for rect in &column_rects {
        assert!(rect.is_finite(), "non-finite column rect: {rect:?}");
    }
    assert!(min_rect.is_finite(), "non-finite min_rect: {min_rect:?}");
    assert_eq!(column_rects[0].left(), 0.0);
}

/// In a bottom-up layout the cursor is infinite downwards,
/// but the columns must still stay within the layout.
#[test]
fn columns_in_bottom_up_layout_are_finite() {
    let (column_rects, min_rect) = columns_in_layout(Layout::bottom_up(Align::LEFT));

    for rect in &column_rects {
        assert!(rect.is_finite(), "non-finite column rect: {rect:?}");
        assert!(
            (0.0..=100.0).contains(&rect.top()) && (0.0..=100.0).contains(&rect.bottom()),
            "column rect outside the layout: {rect:?}"
        );
    }
    assert!(min_rect.is_finite(), "non-finite min_rect: {min_rect:?}");
}
