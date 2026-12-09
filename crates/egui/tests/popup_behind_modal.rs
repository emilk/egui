//! A popup that is behind a modal must not stay open and react to input that belongs to the modal.

use egui::{
    Context, Event, Id, Key, Modifiers, PointerButton, Popup, Pos2, RawInput, Rect, Ui, vec2,
};

#[derive(Default)]
struct TestState {
    show_modal: bool,

    /// Show the menu button inside the modal instead of in the background.
    menu_in_modal: bool,

    /// Was the menu content shown this frame?
    menu_shown: bool,

    /// Did the modal want to close at any point?
    modal_should_close: bool,
    menu_button_pos: Pos2,
}

fn frame(ctx: &Context, events: Vec<Event>, state: &mut TestState) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))),
        events,
        ..Default::default()
    };
    state.menu_shown = false;
    let output = ctx.run_ui(input, |ui| show(ui, state));
    output.drop_without_applying_deltas();
}

fn show(ui: &mut Ui, state: &mut TestState) {
    if !state.menu_in_modal {
        menu_button(ui, state);
    }
    if state.show_modal {
        let modal = egui::Modal::new(Id::unique("modal")).show(ui.ctx(), |ui| {
            if state.menu_in_modal {
                menu_button(ui, state);
            }
            let _ = ui.button("modal button");
        });
        state.modal_should_close |= modal.should_close();
    }
}

fn menu_button(ui: &mut Ui, state: &mut TestState) {
    let response = ui.button("open menu");
    state.menu_button_pos = response.rect.center();
    Popup::menu(&response).show(|ui| {
        state.menu_shown = true;
        let _ = ui.button("menu item");
    });
}

fn click(pos: Pos2) -> Vec<Event> {
    vec![
        Event::PointerMoved(pos),
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        },
        Event::PointerButton {
            pos,
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Modifiers::NONE,
        },
    ]
}

fn escape() -> Vec<Event> {
    vec![
        Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
        Event::Key {
            key: Key::Escape,
            physical_key: None,
            pressed: false,
            repeat: false,
            modifiers: Modifiers::NONE,
        },
    ]
}

fn open_menu(ctx: &Context, state: &mut TestState) {
    frame(ctx, vec![], state);
    frame(ctx, vec![], state);
    frame(ctx, click(state.menu_button_pos), state);
    frame(ctx, vec![], state);
    assert!(Popup::is_any_open(ctx), "the menu should be open");
    assert!(state.menu_shown, "the menu should be shown");
}

/// A menu in the background, with a modal opened on top of it.
#[test]
fn popup_behind_modal_does_not_take_escape() {
    let ctx = Context::default();
    let mut state = TestState::default();
    open_menu(&ctx, &mut state);

    state.show_modal = true;
    frame(&ctx, vec![], &mut state);
    frame(&ctx, vec![], &mut state);

    assert!(
        !state.menu_shown,
        "the menu behind the modal should be closed"
    );
    assert!(
        !Popup::is_any_open(&ctx),
        "the menu behind the modal should not stay open"
    );

    // Escape now belongs to the modal:
    frame(&ctx, escape(), &mut state);
    assert!(
        state.modal_should_close,
        "the modal should see the Escape instead of the hidden menu"
    );
}

/// A menu opened from within the modal is on top of it and keeps the Escape.
#[test]
fn popup_in_modal_keeps_escape() {
    let ctx = Context::default();
    let mut state = TestState {
        show_modal: true,
        menu_in_modal: true,
        ..Default::default()
    };
    frame(&ctx, vec![], &mut state);
    frame(&ctx, vec![], &mut state);
    open_menu(&ctx, &mut state);

    frame(&ctx, escape(), &mut state);
    assert!(
        !state.modal_should_close,
        "the modal should not close while its menu is open"
    );
    frame(&ctx, vec![], &mut state);
    assert!(!state.menu_shown, "the menu should close on Escape");

    frame(&ctx, escape(), &mut state);
    assert!(
        state.modal_should_close,
        "the modal should close on the next Escape"
    );
}
