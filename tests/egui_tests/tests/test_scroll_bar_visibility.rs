//! Repaints requested by a [`ScrollArea`] as the pointer enters and leaves it.

use egui::scroll_area::ScrollBarVisibility;
use egui::{Pos2, ScrollArea, Vec2, ViewportId, pos2};
use egui_kittest::Harness;

/// Frames requested at once in the 60 steps after the pointer enters,
/// and in the 60 after it leaves, a scroll area with floating bars.
fn repaints_on_hover(visibility: ScrollBarVisibility) -> (usize, usize) {
    let mut harness = Harness::builder()
        .with_size(Vec2::new(200.0, 200.0))
        .with_step_dt(1.0 / 60.0)
        .build_ui(move |ui| {
            // The harness turns animations off; the hover fade needs them:
            ui.style_mut().animation_time = egui::Style::default().animation_time;
            ui.spacing_mut().scroll = egui::style::ScrollStyle::floating();
            ui.style_mut().interaction.selectable_labels = false;
            ScrollArea::vertical()
                .auto_shrink(false)
                .scroll_bar_visibility(visibility)
                .show(ui, |ui| {
                    for i in 0..100 {
                        ui.label(format!("Row {i}"));
                    }
                });
        });
    harness.run();

    let mut immediate_repaints = |pointer: Option<Pos2>| {
        match pointer {
            Some(pos) => harness.hover_at(pos),
            None => harness.remove_cursor(),
        }
        (0..60)
            .filter(|_| {
                harness.step();
                harness.output().viewport_output[&ViewportId::ROOT]
                    .repaint_delay
                    .is_zero()
            })
            .count()
    };

    let enter = immediate_repaints(Some(pos2(100.0, 100.0)));
    let leave = immediate_repaints(None);
    (enter, leave)
}

#[test]
fn always_hidden_bars_do_not_animate_on_hover() {
    let (enter, leave) = repaints_on_hover(ScrollBarVisibility::AlwaysHidden);
    assert!(enter <= 2, "entering requested {enter} repaints");
    assert!(leave <= 2, "leaving requested {leave} repaints");
}

#[test]
fn visible_bars_animate_on_hover() {
    let (enter, leave) = repaints_on_hover(ScrollBarVisibility::VisibleWhenNeeded);
    assert!(2 < enter, "entering requested {enter} repaints");
    assert!(2 < leave, "leaving requested {leave} repaints");
}
