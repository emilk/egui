//! Tooltips of disabled widgets must respect the clip rect, like every other interaction.

use egui::{Context, Event, Pos2, RawInput, Rect, ScrollArea, Vec2, pos2, vec2};

/// A disabled widget that is 200 points tall inside a 50 point tall scroll area.
///
/// Only the top 50 points are visible; the rest is clipped away.
fn disabled_tall_widget_in_scroll_area(ctx: &Context, pointer_pos: Pos2, tooltip_shown: &mut bool) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0))),
        events: vec![Event::PointerMoved(pointer_pos)],
        ..Default::default()
    };
    let output = ctx.run_ui(input, |ui| {
        ui.add_space(100.0);
        ScrollArea::vertical().max_height(50.0).show(ui, |ui| {
            ui.add_enabled(
                false,
                egui::Button::new("disabled").min_size(Vec2::new(300.0, 200.0)),
            )
            .on_disabled_hover_ui(|ui| {
                *tooltip_shown = true;
                ui.label("tooltip");
            });
        });
    });
    output.drop_without_applying_deltas();
}

#[test]
fn disabled_widget_tooltip_respects_clip_rect() {
    let ctx = Context::default();
    ctx.global_style_mut(|style| {
        style.interaction.tooltip_delay = 0.0;
        style.interaction.show_tooltips_only_when_still = false;
    });

    let mut tooltip_shown = false;

    // The widget is laid out at y = 100..300, but only y = 100..150 is visible.
    // The pointer below the scroll area is inside the unclipped widget rect.
    disabled_tall_widget_in_scroll_area(&ctx, pos2(100.0, 200.0), &mut tooltip_shown);
    disabled_tall_widget_in_scroll_area(&ctx, pos2(100.0, 200.0), &mut tooltip_shown);
    assert!(
        !tooltip_shown,
        "the tooltip of a disabled widget should not show where the widget is clipped away"
    );

    // Sanity check: over the visible part of the widget the tooltip does show.
    disabled_tall_widget_in_scroll_area(&ctx, pos2(100.0, 125.0), &mut tooltip_shown);
    disabled_tall_widget_in_scroll_area(&ctx, pos2(100.0, 125.0), &mut tooltip_shown);
    assert!(
        tooltip_shown,
        "the tooltip should show over the visible part of the disabled widget"
    );
}
