//! Regression test: a widget focused by arrow-key navigation must report `gained_focus`.

use egui::{Context, Event, Id, Key, Modifiers, RawInput, Rect, pos2, vec2};

fn press(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

fn run(ctx: &Context, events: Vec<Event>, ui_fn: impl FnMut(&mut egui::Ui)) {
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            events,
            focused: true,
            ..Default::default()
        },
        ui_fn,
    );
    output.textures_delta.clear(); // no renderer here to consume the font atlas
}

#[test]
fn arrow_key_focus_reports_gained_focus() {
    let ctx = Context::default();
    let mut ids = [None::<Id>; 2];
    let mut gained = [false; 2];

    // Frame 1: give the first button the focus.
    run(&ctx, vec![], |ui| {
        for (i, id) in ids.iter_mut().enumerate() {
            *id = Some(ui.button(format!("b{i}")).id);
        }
        ui.memory_mut(|mem| mem.request_focus(ids[0].unwrap()));
    });

    // Frame 2: ArrowDown asks to move the focus to the second button.
    run(&ctx, vec![press(Key::ArrowDown)], |ui| {
        for (i, id) in ids.iter_mut().enumerate() {
            *id = Some(ui.button(format!("b{i}")).id);
        }
    });

    // Frame 3: the newly focused widget must have seen `gained_focus`.
    run(&ctx, vec![], |ui| {
        for (i, gained) in gained.iter_mut().enumerate() {
            *gained = ui.button(format!("b{i}")).gained_focus();
        }
    });

    assert_eq!(
        ctx.memory(|mem| mem.focused()),
        ids[1],
        "ArrowDown should move the focus to the second button"
    );
    assert!(
        gained[1],
        "the widget focused by ArrowDown should report gained_focus"
    );
    assert!(
        !gained[0],
        "the widget that lost focus should not report gained_focus"
    );
}
