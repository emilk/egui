//! Regression tests for the columns of a vertically wrapping layout.

use egui::{Align, Context, Layout, Rect, UiBuilder, Vec2, pos2};

struct WrappingLayout {
    rects: Vec<Rect>,
    min_rect: Rect,
    spacing: Vec2,
}

/// Allocate `count` widgets of `size` in a wrapping layout with the given `max_rect`.
fn allocate_in_wrapping_layout(
    layout: Layout,
    max_rect: Rect,
    size: Vec2,
    count: usize,
) -> WrappingLayout {
    let ctx = Context::default();
    ctx.set_pixels_per_point(1.0);
    let mut rects = Vec::new();
    let mut min_rect = Rect::NOTHING;
    let mut spacing = Vec2::ZERO;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        spacing = ui.spacing().item_spacing;
        let mut child = ui.new_child(UiBuilder::new().max_rect(max_rect).layout(layout));
        for _ in 0..count {
            let (_, rect) = child.allocate_space(size);
            rects.push(rect);
        }
        min_rect = child.min_rect();
    });
    output.textures_delta.clear();
    WrappingLayout {
        rects,
        min_rect,
        spacing,
    }
}

/// In a top-down wrapping layout the next column must be placed after the contents of
/// the previous column, not after the whole layout rect.
#[test]
fn wrapping_columns_pack_after_content() {
    let max_rect = Rect::from_min_size(pos2(10.0, 10.0), Vec2::new(200.0, 100.0));
    let size = Vec2::new(60.0, 30.0);
    let WrappingLayout {
        rects,
        min_rect,
        spacing,
    } = allocate_in_wrapping_layout(
        Layout::top_down(Align::Min).with_main_wrap(true),
        max_rect,
        size,
        6,
    );

    for rect in &rects {
        assert!(rect.is_finite(), "non-finite widget rect: {rect:?}");
        assert_eq!(rect.size(), size);
    }

    let first_wrapped = first_wrapped_index(&rects);
    let second_column = rects[first_wrapped];
    assert_eq!(
        second_column.left(),
        rects[0].right() + spacing.x,
        "the second column should start right after the first column's contents"
    );
    assert!(
        second_column.left() < max_rect.right(),
        "the second column starts outside the layout: {second_column:?} (max_rect: {max_rect:?})"
    );

    assert_eq!(min_rect.min, max_rect.min);
    assert_eq!(min_rect.max, rects.last().unwrap().max);
}

/// The same, but in a layout that is unbounded to the right
/// (e.g. a horizontally scrolling `ScrollArea`): the cursor is infinitely wide, so the
/// column must be placed after the contents or every widget of the second column ends
/// up at infinity.
#[test]
fn wrapping_columns_in_unbounded_layout_stay_finite() {
    let max_rect = Rect::from_min_size(pos2(10.0, 10.0), Vec2::new(f32::INFINITY, 100.0));
    let size = Vec2::new(60.0, 30.0);
    let WrappingLayout {
        rects,
        min_rect,
        spacing,
    } = allocate_in_wrapping_layout(
        Layout::top_down(Align::Min).with_main_wrap(true),
        max_rect,
        size,
        6,
    );

    for (i, rect) in rects.iter().enumerate() {
        assert!(rect.is_finite(), "widget {i} is not finite: {rect:?}");
        assert_eq!(rect.size(), size);
    }
    assert!(min_rect.is_finite(), "min_rect is not finite: {min_rect:?}");

    let first_wrapped = first_wrapped_index(&rects);
    assert_eq!(
        rects[first_wrapped].left(),
        rects[0].right() + spacing.x,
        "the second column should start right after the first column's contents"
    );
}

/// A justified wrapping layout still makes every column as wide as the layout,
/// so the columns keep tiling at the layout width.
#[test]
fn justified_wrapping_columns_fill_the_layout_width() {
    let max_rect = Rect::from_min_size(pos2(10.0, 10.0), Vec2::new(200.0, 100.0));
    let size = Vec2::new(60.0, 30.0);
    let layout = Layout::top_down(Align::Min)
        .with_main_wrap(true)
        .with_cross_justify(true);
    let WrappingLayout { rects, spacing, .. } =
        allocate_in_wrapping_layout(layout, max_rect, size, 6);

    for rect in &rects {
        assert_eq!(rect.width(), max_rect.width());
    }
    let first_wrapped = first_wrapped_index(&rects);
    assert_eq!(rects[first_wrapped].left(), max_rect.right() + spacing.x);
}

/// Bottom-up wrapping columns are packed after the contents too.
#[test]
fn bottom_up_wrapping_columns_pack_after_content() {
    let max_rect = Rect::from_min_size(pos2(10.0, 10.0), Vec2::new(200.0, 100.0));
    let size = Vec2::new(60.0, 30.0);
    let WrappingLayout {
        rects,
        min_rect,
        spacing,
    } = allocate_in_wrapping_layout(
        Layout::bottom_up(Align::Min).with_main_wrap(true),
        max_rect,
        size,
        6,
    );

    for rect in &rects {
        assert!(rect.is_finite(), "non-finite widget rect: {rect:?}");
        assert_eq!(rect.size(), size);
    }
    assert_eq!(rects[0].bottom(), max_rect.bottom());
    let first_wrapped = (1..rects.len())
        .find(|&i| rects[i].bottom() == rects[0].bottom())
        .expect("no column was started");
    assert_eq!(
        rects[first_wrapped].left(),
        rects[0].right() + spacing.x,
        "the second column should start right after the first column's contents"
    );
    assert!(min_rect.is_finite(), "min_rect is not finite: {min_rect:?}");
    assert_eq!(min_rect.min.x, max_rect.min.x);
    assert_eq!(min_rect.max.y, max_rect.max.y);
}

fn first_wrapped_index(rects: &[Rect]) -> usize {
    (1..rects.len())
        .find(|&i| rects[i].top() == rects[0].top())
        .expect("no column was started")
}
