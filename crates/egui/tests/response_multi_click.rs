//! Regression test for multi-click `OutputEvent`s from `Response::widget_info`.

use egui::{
    Button, Context, Event, Modifiers, PointerButton, RawInput, Rect, Vec2, output::OutputEvent,
    pos2, vec2,
};

fn run(ctx: &Context, events: Vec<Event>) -> (Vec<OutputEvent>, Rect) {
    let mut rect = Rect::NOTHING;
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            ..Default::default()
        },
        |ui| {
            rect = ui.add_sized(Vec2::new(100.0, 30.0), Button::new("")).rect;
        },
    );
    let events = core::mem::take(&mut output.platform_output.events);
    output.drop_without_applying_deltas();
    (events, rect)
}

fn button_frame(pos: egui::Pos2, pressed: bool) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed,
            modifiers: Modifiers::NONE,
        },
    ]
}

#[test]
fn double_click_reports_double_clicked_output_event() {
    let ctx = Context::default();
    let (_, rect) = run(&ctx, vec![]);
    let pos = rect.center();

    let mut release_events = Vec::new();
    for _ in 0..2 {
        run(&ctx, button_frame(pos, true));
        release_events = run(&ctx, button_frame(pos, false)).0;
    }

    assert!(
        release_events
            .iter()
            .any(|event| matches!(event, OutputEvent::DoubleClicked(_))),
        "expected a DoubleClicked output event on the second click, got {release_events:?}"
    );
}

#[test]
fn triple_click_reports_triple_clicked_output_event() {
    let ctx = Context::default();
    let (_, rect) = run(&ctx, vec![]);
    let pos = rect.center();

    let mut release_events = Vec::new();
    for _ in 0..3 {
        run(&ctx, button_frame(pos, true));
        release_events = run(&ctx, button_frame(pos, false)).0;
    }

    assert!(
        release_events
            .iter()
            .any(|event| matches!(event, OutputEvent::TripleClicked(_))),
        "expected a TripleClicked output event on the third click, got {release_events:?}"
    );
}
