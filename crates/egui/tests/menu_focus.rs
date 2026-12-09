use core::cell::Cell;

use egui::{Context, Event, Key, Modifiers, Pos2, RawInput, Rect, Ui, Vec2};

fn run_frame(ctx: &Context, events: Vec<Event>, ui: &mut impl FnMut(&mut Ui)) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, Vec2::splat(400.0))),
        events,
        ..Default::default()
    };
    let output = ctx.run_ui(input, |root| ui(root));
    output.drop_without_applying_deltas();
}

fn press(ctx: &Context, key: Key, ui: &mut impl FnMut(&mut Ui)) {
    let events = vec![Event::Key {
        key,
        physical_key: None,
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }];
    run_frame(ctx, events, ui);
    // Focus requests are applied on the following pass; let the menu settle as well.
    run_frame(ctx, vec![], ui);
    run_frame(ctx, vec![], ui);
}

/// Escape should return focus to the button that opened the menu.
#[test]
fn escape_returns_focus_to_the_menu_button() {
    let ctx = Context::default();
    let button_id = Cell::new(None);
    let item_id = Cell::new(None);
    let child_id = Cell::new(None);
    let mut ui = |ui: &mut Ui| {
        let response = ui.menu_button("menu", |ui| {
            item_id.set(Some(ui.button("item").id));
            ui.menu_button("submenu", |ui| {
                child_id.set(Some(ui.button("child").id));
            });
        });
        button_id.set(Some(response.response.id));
    };

    run_frame(&ctx, vec![], &mut ui);
    let button = button_id.get().expect("the menu button");
    ctx.memory_mut(|mem| mem.request_focus(button));
    run_frame(&ctx, vec![], &mut ui);
    assert_eq!(ctx.memory(|mem| mem.focused()), Some(button));

    press(&ctx, Key::Enter, &mut ui);
    press(&ctx, Key::ArrowDown, &mut ui);
    let item = item_id.get().expect("the menu entry");
    assert_eq!(ctx.memory(|mem| mem.focused()), Some(item));

    press(&ctx, Key::Escape, &mut ui);
    assert_eq!(
        ctx.memory(|mem| mem.focused()),
        Some(button),
        "Escape should return focus to the menu button"
    );

    // Escape in a submenu closes every level and still returns to the top-level button.
    press(&ctx, Key::Enter, &mut ui);
    press(&ctx, Key::ArrowDown, &mut ui);
    press(&ctx, Key::ArrowDown, &mut ui);
    press(&ctx, Key::ArrowRight, &mut ui);
    assert_eq!(
        ctx.memory(|mem| mem.focused()),
        Some(child_id.get().expect("the child entry"))
    );
    press(&ctx, Key::Escape, &mut ui);
    assert_eq!(
        ctx.memory(|mem| mem.focused()),
        Some(button),
        "Escape in a submenu should return focus to the top-level menu button"
    );
}

/// An entry that closes its menu should return focus to the button as well.
#[test]
fn activating_an_entry_returns_focus_to_the_menu_button() {
    let ctx = Context::default();
    let button_id = Cell::new(None);
    let item_id = Cell::new(None);
    let mut ui = |ui: &mut Ui| {
        let response = ui.menu_button("menu", |ui| {
            let item = ui.button("item");
            item_id.set(Some(item.id));
            if item.clicked() {
                ui.close();
            }
        });
        button_id.set(Some(response.response.id));
    };

    run_frame(&ctx, vec![], &mut ui);
    let button = button_id.get().expect("the menu button");
    ctx.memory_mut(|mem| mem.request_focus(button));
    run_frame(&ctx, vec![], &mut ui);

    press(&ctx, Key::Enter, &mut ui);
    press(&ctx, Key::ArrowDown, &mut ui);
    let item = item_id.get().expect("the menu entry");
    assert_eq!(ctx.memory(|mem| mem.focused()), Some(item));

    press(&ctx, Key::Enter, &mut ui);
    assert_eq!(
        ctx.memory(|mem| mem.focused()),
        Some(button),
        "closing the menu from an entry should return focus to the menu button"
    );
}
