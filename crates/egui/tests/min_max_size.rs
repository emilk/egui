//! Regression tests for the min/max size setters on [`egui::Ui`].

use egui::{Align, Context, Layout, Rect, Ui, UiBuilder, pos2, vec2};

fn run_in_child(layout: Layout, add_contents: impl FnOnce(&mut Ui)) {
    let ctx = Context::default();
    let mut add_contents = Some(add_contents);
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let max_rect = Rect::from_min_size(pos2(0.0, 0.0), vec2(500.0, 500.0));
        let mut child = ui.new_child(UiBuilder::new().max_rect(max_rect).layout(layout));
        if let Some(add_contents) = add_contents.take() {
            add_contents(&mut child);
        }
    });
    output.textures_delta.clear();
}

/// Setting the max width must not move the cursor back to the start of the layout,
/// which would let the next widget overlap the ones already added.
#[test]
fn set_max_width_keeps_the_cursor_in_place() {
    for layout in [
        Layout::left_to_right(Align::Center),
        Layout::right_to_left(Align::Center),
    ] {
        run_in_child(layout, |ui| {
            let (_, first) = ui.allocate_space(vec2(100.0, 10.0));
            ui.set_max_width(50.0);
            let (_, second) = ui.allocate_space(vec2(10.0, 10.0));
            assert!(
                !second.intersects(first),
                "widgets overlap: {first:?} and {second:?} ({layout:?})"
            );
        });
    }
}

/// Same as [`set_max_width_keeps_the_cursor_in_place`], but for heights.
#[test]
fn set_max_height_keeps_the_cursor_in_place() {
    for layout in [Layout::top_down(Align::Min), Layout::bottom_up(Align::Min)] {
        run_in_child(layout, |ui| {
            let (_, first) = ui.allocate_space(vec2(10.0, 100.0));
            ui.set_max_height(50.0);
            let (_, second) = ui.allocate_space(vec2(10.0, 10.0));
            assert!(
                !second.intersects(first),
                "widgets overlap: {first:?} and {second:?} ({layout:?})"
            );
        });
    }
}

/// `shrink_width_to_current` must actually limit the width of the next widget
/// to the current content width.
#[test]
fn shrink_width_to_current_limits_the_next_widget() {
    for layout in [
        Layout::left_to_right(Align::Center),
        Layout::right_to_left(Align::Center),
    ] {
        run_in_child(layout, |ui| {
            ui.allocate_space(vec2(100.0, 10.0));
            ui.shrink_width_to_current();
            assert!(
                ui.available_width() <= 100.0 + 0.1,
                "available width after shrinking: {} ({layout:?})",
                ui.available_width()
            );
        });
    }
}

/// `shrink_height_to_current` must actually limit the height of the next widget
/// to the current content height.
#[test]
fn shrink_height_to_current_limits_the_next_widget() {
    for layout in [Layout::top_down(Align::Min), Layout::bottom_up(Align::Min)] {
        run_in_child(layout, |ui| {
            ui.allocate_space(vec2(10.0, 100.0));
            ui.shrink_height_to_current();
            assert!(
                ui.available_height() <= 100.0 + 0.1,
                "available height after shrinking: {} ({layout:?})",
                ui.available_height()
            );
        });
    }
}

fn run_in_child_with_max_rect(layout: Layout, max_rect: Rect, add_contents: impl FnOnce(&mut Ui)) {
    let ctx = Context::default();
    let mut add_contents = Some(add_contents);
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let mut child = ui.new_child(UiBuilder::new().max_rect(max_rect).layout(layout));
        if let Some(add_contents) = add_contents.take() {
            add_contents(&mut child);
        }
    });
    output.textures_delta.clear();
}

/// Setting a larger max width must grow the available width, even when the
/// width is on the cross axis (e.g. the width of a tooltip in a vertical layout).
#[test]
fn set_max_width_can_grow_the_available_width() {
    for layout in [Layout::top_down(Align::Min), Layout::bottom_up(Align::Min)] {
        run_in_child_with_max_rect(
            layout,
            Rect::from_min_size(pos2(0.0, 0.0), vec2(50.0, 50.0)),
            |ui| {
                ui.set_max_width(300.0);
                assert_eq!(ui.available_width(), 300.0, "{layout:?}");
            },
        );
    }
}

/// Same as [`set_max_width_can_grow_the_available_width`], but for heights.
#[test]
fn set_max_height_can_grow_the_available_height() {
    for layout in [
        Layout::left_to_right(Align::Min),
        Layout::right_to_left(Align::Min),
    ] {
        run_in_child_with_max_rect(
            layout,
            Rect::from_min_size(pos2(0.0, 0.0), vec2(50.0, 50.0)),
            |ui| {
                ui.set_max_height(300.0);
                assert_eq!(ui.available_height(), 300.0, "{layout:?}");
            },
        );
    }
}
