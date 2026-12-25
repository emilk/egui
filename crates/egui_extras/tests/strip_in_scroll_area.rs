use egui::{Context, Pos2, Rect, ScrollArea, Ui, vec2};
use egui_extras::{Size, StripBuilder};

/// Show three horizontal strips in the given [`ScrollArea`], and return their heights.
fn strip_heights(scroll_area: impl Fn() -> ScrollArea, clip: bool) -> Vec<f32> {
    let ctx = Context::default();
    let mut heights = Vec::new();

    // A few frames, to make sure the layout is stable:
    for _ in 0..3 {
        heights.clear();
        let input = egui::RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            scroll_area().show(ui, |ui| {
                for item in ["first", "second", "third"] {
                    let response = ui
                        .push_id(item, |ui| {
                            StripBuilder::new(ui)
                                .size(Size::exact(100.0))
                                .clip(clip)
                                .horizontal(|mut strip| {
                                    strip.cell(|ui: &mut Ui| {
                                        ui.allocate_space(vec2(50.0, 20.0));
                                    });
                                })
                        })
                        .inner;
                    heights.push(response.rect.height());
                }
            });
        });
        output.drop_without_applying_deltas();
    }

    heights
}

/// Horizontal strips in a vertical [`ScrollArea`] are as high as their contents.
///
/// See <https://github.com/emilk/egui/issues/9318>.
#[test]
fn horizontal_strips_in_vertical_scroll_area_fit_contents() {
    for auto_shrink in [false, true] {
        for clip in [false, true] {
            let heights = strip_heights(|| ScrollArea::vertical().auto_shrink(auto_shrink), clip);
            assert_eq!(
                heights, [20.0; 3],
                "auto_shrink: {auto_shrink}, clip: {clip}"
            );
        }
    }
}

/// Without vertical scrolling, the first horizontal strip still fills the available height.
#[test]
fn horizontal_strip_in_horizontal_scroll_area_fills_height() {
    for clip in [false, true] {
        let heights = strip_heights(|| ScrollArea::horizontal().auto_shrink(false), clip);
        assert_eq!(heights[0], 600.0, "clip: {clip}");
    }
}
