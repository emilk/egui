//! Tests of [`egui::ScrollArea`].

use egui::{Context, Event, PointerButton, Pos2, RawInput, Rect, ScrollArea, Vec2, pos2, vec2};

fn raw_input(events: Vec<Event>, time: f64) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0))),
        events,
        time: Some(time),
        ..Default::default()
    }
}

fn press(pos: Pos2) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    }
}

/// A scroll bar shorter than [`egui::style::ScrollStyle::handle_min_length`] must not
/// invert its handle: dragging the handle towards the start must not scroll to the end
/// (and must not panic in the handle geometry).
#[test]
fn short_scroll_bar_does_not_invert_handle_drag() {
    let ctx = Context::default();
    ctx.set_fonts(egui::FontDefinitions::empty());

    let scroll_bar_rect = Rect::from_min_size(pos2(90.0, 0.0), vec2(10.0, 8.0));
    let mut offset = Vec2::ZERO;

    let frames = [
        vec![],                                     // first frame: the scroll bar fades in
        vec![],                                     // second frame
        vec![press(pos2(95.0, 6.0))],               // grab the handle
        vec![Event::PointerMoved(pos2(95.0, 2.0))], // drag it towards the start
    ];

    for (i, events) in frames.into_iter().enumerate() {
        let output = ctx.run_ui(raw_input(events, i as f64 * 0.1), |ui| {
            let output = ScrollArea::vertical()
                .max_height(8.0)
                .min_scrolled_height(0.0)
                .scroll_bar_rect(scroll_bar_rect)
                .show(ui, |ui| {
                    ui.allocate_space(vec2(100.0, 200.0));
                });
            offset = output.state.unclamped_offset();
        });
        output.drop_without_applying_deltas();
    }

    assert_eq!(
        offset.y, 0.0,
        "dragging the handle towards the start scrolled the content instead"
    );
}
