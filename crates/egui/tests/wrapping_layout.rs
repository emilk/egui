//! Regression tests for wrapping layouts.

use egui::{Align, Context, Direction, Layout, Rect, UiBuilder, Vec2, pos2};

/// A wrapping layout with justification must stay finite.
///
/// The cursor is infinite along the main axis, so filling the main axis from the
/// cursor width/height made the frame (and in turn `min_rect`) infinite.
#[test]
fn justified_wrapping_layout_stays_finite() {
    let max_rect = Rect::from_min_size(pos2(100.0, 100.0), Vec2::new(200.0, 100.0));
    let child_size = Vec2::new(30.0, 10.0);

    let ctx = Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        for main_dir in [
            Direction::LeftToRight,
            Direction::RightToLeft,
            Direction::TopDown,
            Direction::BottomUp,
        ] {
            for (main_justify, cross_justify) in [(true, false), (false, true), (true, true)] {
                let layout = Layout::from_main_dir_and_cross_align(main_dir, Align::Center)
                    .with_main_wrap(true)
                    .with_main_justify(main_justify)
                    .with_cross_justify(cross_justify);

                let mut child = ui.new_child(UiBuilder::new().max_rect(max_rect).layout(layout));

                let (_, rect) = child.allocate_space(child_size);

                let msg = format!(
                    "{main_dir:?} (main_justify: {main_justify}, cross_justify: {cross_justify})"
                );

                assert!(
                    rect.is_finite(),
                    "{msg}: widget rect is not finite: {rect:?}"
                );
                assert!(
                    child.min_rect().is_finite(),
                    "{msg}: min_rect is not finite: {:?}",
                    child.min_rect()
                );

                // The main axis is justified to the available row/column, while the
                // cross axis is only as large as the widget (or justified too).
                let expected_size = if layout.is_horizontal() {
                    Vec2::new(
                        if main_justify {
                            max_rect.width()
                        } else {
                            child_size.x
                        },
                        if cross_justify {
                            max_rect.height()
                        } else {
                            child_size.y
                        },
                    )
                } else {
                    Vec2::new(
                        if cross_justify {
                            max_rect.width()
                        } else {
                            child_size.x
                        },
                        if main_justify {
                            max_rect.height()
                        } else {
                            child_size.y
                        },
                    )
                };
                assert_eq!(rect.size(), expected_size, "{msg}: unexpected widget size");
            }
        }
    });
    output.textures_delta.clear();
}
