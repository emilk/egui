//! Regression tests for the toggle button of a [`CollapsingState`] header.
//!
//! [`CollapsingState::show_header`] reserves an arrow column to the left of the
//! custom header contents. The toggle used to be only as tall as the arrow
//! glyph itself, so with a header taller than one line most of that column was
//! dead, and the arrow was pinned to the top of the header.

use egui::{
    Context, Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, Ui, Vec2,
    collapsing_header::CollapsingState,
};

struct Harness {
    ctx: Context,
    time: f64,
    events: Vec<Event>,
}

impl Harness {
    fn new() -> Self {
        Self {
            ctx: Context::default(),
            time: 0.0,
            events: Vec::new(),
        }
    }

    fn frame(&mut self, add: impl FnMut(&mut Ui)) {
        let raw = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::new(400.0, 400.0))),
            time: Some(self.time),
            predicted_dt: 1.0 / 60.0,
            events: core::mem::take(&mut self.events),
            ..Default::default()
        };
        self.time += 1.0 / 60.0;
        let output = self.ctx.run_ui(raw, add);
        output.drop_without_applying_deltas();
    }
}

/// What a frame of [`show_custom_header`] reported.
struct Frame {
    /// The toggle button hit area.
    toggle: Rect,

    /// The whole header row.
    row: Rect,

    /// The id of the collapsing state.
    id: Id,
}

fn show_custom_header(ui: &mut Ui, header_rows: usize) -> Frame {
    let id = ui.make_persistent_id("custom_header");
    let state = CollapsingState::load_with_default_open(ui.ctx(), id, false);

    let (toggle, header, _body) = state
        .show_header(ui, |ui| {
            ui.vertical(|ui| {
                for row in 0..header_rows {
                    ui.label(format!("header row {row}"));
                }
            });
        })
        .body(|ui| {
            ui.label("body");
        });
    Frame {
        toggle: toggle.rect,
        row: header.response.rect,
        id,
    }
}

#[test]
fn toggle_of_a_tall_custom_header_spans_the_header_height() {
    let mut harness = Harness::new();
    let mut frame = None;
    harness.frame(|ui| frame = Some(show_custom_header(ui, 3)));
    let frame = frame.unwrap();

    assert!(
        frame.row.height() > 30.0,
        "the header should be several rows tall: {:?}",
        frame.row
    );
    assert!(
        frame.toggle.y_range().contains(frame.row.center().y),
        "the toggle hit area should cover the whole header: row={:?} toggle={:?}",
        frame.row,
        frame.toggle
    );
}

#[test]
fn clicking_the_arrow_column_of_a_tall_custom_header_toggles_it() {
    let mut harness = Harness::new();
    let mut latest = None;
    harness.frame(|ui| latest = Some(show_custom_header(ui, 3)));
    let frame = latest.take().unwrap();

    // Click in the arrow column, vertically centered on the header,
    // i.e. below the arrow glyph itself:
    let pos = Pos2::new(frame.toggle.center().x, frame.row.center().y);
    harness.events.push(Event::PointerMoved(pos));
    harness.events.push(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
    });
    harness.frame(|ui| latest = Some(show_custom_header(ui, 3)));
    harness.events.push(Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::default(),
    });
    harness.frame(|ui| latest = Some(show_custom_header(ui, 3)));

    let state = CollapsingState::load(&harness.ctx, latest.unwrap().id).expect("stored state");
    assert!(
        state.is_open(),
        "clicking the arrow column at the header center should open the header"
    );
}

#[test]
fn toggle_of_a_one_line_custom_header_is_centered() {
    let mut harness = Harness::new();
    let mut frame = None;
    harness.frame(|ui| frame = Some(show_custom_header(ui, 1)));
    let frame = frame.unwrap();

    assert!(
        (frame.toggle.center().y - frame.row.center().y).abs() < 0.5,
        "the toggle should be vertically centered on the header: row={:?} toggle={:?}",
        frame.row,
        frame.toggle
    );
}
