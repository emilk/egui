//! A press that has already been reported as a drag must not also report a
//! click when the button is released.

use egui::{
    Context, Event, Id, InputOptions, Modifiers, PointerButton, Pos2, RawInput, Rect, Response,
    Sense, Style, Ui, pos2, vec2,
};

/// How far outside its rect a widget can still be hit.
fn interact_radius() -> f32 {
    Style::default().interaction.interact_radius
}

/// How far the pointer may move before a press is decidedly a drag.
fn max_click_dist() -> f32 {
    InputOptions::default().max_click_dist
}

fn pointer_button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

struct Sim {
    ctx: Context,
    id: Id,
    rect: Rect,
    time: f64,
}

impl Sim {
    fn new() -> Self {
        Self {
            ctx: Context::default(),
            id: Id::unique("click_and_drag"),
            rect: Rect::from_min_size(pos2(100.0, 100.0), vec2(50.0, 20.0)),
            time: 0.0,
        }
    }

    /// Run one frame and return the response of the widget.
    fn step(&mut self, events: Vec<Event>) -> Response {
        self.time += 0.05;
        let mut response = None;
        let output = self.ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 400.0))),
                time: Some(self.time),
                events,
                ..Default::default()
            },
            |ui: &mut Ui| {
                response = Some(ui.interact(self.rect, self.id, Sense::click_and_drag()));
            },
        );
        output.drop_without_applying_deltas();
        response.expect("the widget should have been shown")
    }
}

/// A press that has left its widget is a drag, and stays a drag when released.
#[test]
fn release_after_reported_drag_is_not_a_click() {
    assert!(
        interact_radius() < max_click_dist(),
        "this test needs a window where the pointer has left the widget \
         but the press could still be a click"
    );

    let mut sim = Sim::new();
    let grab = pos2(sim.rect.right(), sim.rect.center().y);
    // Halfway between "no longer hit" and "no longer a click":
    let half_way = interact_radius() + (max_click_dist() - interact_radius()) / 2.0;
    let away = grab + vec2(half_way, 0.0);

    // Register the widget so it takes part in hit-testing from the next frame on.
    sim.step(vec![Event::PointerMoved(grab)]);
    sim.step(vec![]);

    sim.step(vec![pointer_button(grab, true)]);
    let moved = sim.step(vec![Event::PointerMoved(away)]);
    assert!(
        moved.dragged(),
        "a press that left the widget should be a drag"
    );

    let released = sim.step(vec![pointer_button(away, false)]);
    assert!(released.drag_stopped(), "the drag should end on release");
    assert!(
        !released.clicked(),
        "a press that was already reported as a drag must not also be a click"
    );
}

/// The same gesture, but released while still on the widget, is a click.
#[test]
fn release_on_widget_is_still_a_click() {
    let mut sim = Sim::new();
    let grab = sim.rect.center();
    let twitch = grab + vec2(2.0, 0.0);

    sim.step(vec![Event::PointerMoved(grab)]);
    sim.step(vec![]);

    sim.step(vec![pointer_button(grab, true)]);
    let moved = sim.step(vec![Event::PointerMoved(twitch)]);
    assert!(
        !moved.dragged(),
        "a small move inside the widget is no drag"
    );

    let released = sim.step(vec![pointer_button(twitch, false)]);
    assert!(released.clicked(), "a release on the widget should click");
}
