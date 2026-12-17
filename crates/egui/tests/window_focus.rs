//! Tab should not stop on the window title bar, which has no focus indication
//! and no keyboard action.

use egui::{Context, Event, FontDefinitions, Key, Modifiers, RawInput, Rect, Ui, Vec2, pos2};

fn run(ctx: &Context, events: Vec<Event>, mut show: impl FnMut(&mut Ui)) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), Vec2::new(800.0, 600.0))),
        events,
        ..Default::default()
    };
    let output = ctx.run_ui(input, |root| show(root));
    output.drop_without_applying_deltas();
}

fn tab() -> Event {
    Event::Key {
        key: Key::Tab,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn tab_does_not_stop_at_the_window_title_bar() {
    let ctx = Context::default();
    ctx.set_fonts(FontDefinitions::empty());

    let mut inside = None;
    let mut show = |ui: &mut Ui| {
        let ctx = ui.ctx().clone();
        egui::Window::new("Window").show(&ctx, |ui| {
            inside = Some(ui.button("Inside").id);
        });
    };

    run(&ctx, vec![], &mut show); // First frame: the window is measured
    run(&ctx, vec![tab()], &mut show); // Focuses the collapse button
    run(&ctx, vec![tab()], &mut show); // Must reach the first widget, not the title bar

    assert_eq!(ctx.memory(|m| m.focused()), inside);
}
