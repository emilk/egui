use egui::{
    Context, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Rect, TextEdit, Vec2, pos2,
    vec2,
};

/// Run one pass with a focusable `TextEdit`, and report whether egui asked the integration to
/// interrupt IME composition.
fn pass(ctx: &Context, text: &mut String, events: Vec<Event>) -> bool {
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            events,
            focused: true,
            ..Default::default()
        },
        |ui| {
            ui.add(TextEdit::singleline(text));
        },
    );
    output.textures_delta.clear(); // no renderer here to consume the font atlas
    output
        .platform_output
        .ime
        .is_some_and(|ime| ime.should_interrupt_composition)
}

fn press(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    }
}

/// Focusing a `TextEdit` interrupts IME composition; so does a new click inside it once focused
/// (the caret moves). Dragging after that press must not interrupt on every pass: on Android that
/// hides and re-shows the soft keyboard, making the UI flicker (#8884).
#[test]
fn ime_is_interrupted_by_clicks_but_not_by_dragging() {
    let ctx = Context::default();
    let mut text = "hello world".to_owned();
    let inside = pos2(30.0, 15.0);
    let elsewhere = pos2(70.0, 15.0);

    pass(&ctx, &mut text, vec![]);

    assert!(
        pass(
            &ctx,
            &mut text,
            vec![
                Event::PointerMoved(inside),
                press(inside, true),
                press(inside, false),
            ],
        ),
        "focusing the TextEdit should interrupt IME composition"
    );

    assert!(
        pass(
            &ctx,
            &mut text,
            vec![
                Event::PointerMoved(elsewhere),
                press(elsewhere, true),
                press(elsewhere, false),
            ],
        ),
        "a new click inside the focused TextEdit moves the caret and should interrupt"
    );

    // Press (a new press may interrupt), then drag to select without releasing.
    pass(
        &ctx,
        &mut text,
        vec![Event::PointerMoved(inside), press(inside, true)],
    );
    let mut interrupted = false;
    for dx in 1..6 {
        let to = inside + Vec2::new(dx as f32 * 8.0, 0.0);
        interrupted |= pass(&ctx, &mut text, vec![Event::PointerMoved(to)]);
    }
    assert!(
        !interrupted,
        "IME composition was interrupted while dragging inside the focused TextEdit"
    );
    pass(
        &ctx,
        &mut text,
        vec![press(inside + Vec2::new(40.0, 0.0), false)],
    );
}

/// Run one pass with two focusable `TextEdit`s, and report whether egui asked the
/// integration to interrupt IME composition, plus who has focus at the end.
fn pass_two(
    ctx: &Context,
    a: &mut String,
    b: &mut String,
    events: Vec<Event>,
) -> (bool, Option<Id>) {
    let mut focused = None;
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            events,
            focused: true,
            ..Default::default()
        },
        |ui| {
            ui.add(TextEdit::singleline(a).id(Id::unique("a")));
            ui.add(TextEdit::singleline(b).id(Id::unique("b")));
            focused = ui.memory(|mem| mem.focused());
        },
    );
    output.textures_delta.clear(); // no renderer here to consume the font atlas
    (
        output
            .platform_output
            .ime
            .is_some_and(|ime| ime.should_interrupt_composition),
        focused,
    )
}

/// Tabbing from one `TextEdit` to another moves the focus. The IME composition belongs to
/// the widget that owns the focus, so it must be interrupted instead of following the focus.
#[test]
fn ime_is_interrupted_when_tab_moves_focus_between_text_edits() {
    let ctx = Context::default();
    let mut a = String::new();
    let mut b = String::new();
    let focus = |id| ctx.memory_mut(|mem| mem.request_focus(id));

    // Let both widgets register themselves, and give each one some cursor state
    // (a TextEdit only emits IME output once it has been focused).
    pass_two(&ctx, &mut a, &mut b, vec![]);
    focus(Id::unique("a"));
    pass_two(&ctx, &mut a, &mut b, vec![]);
    focus(Id::unique("b"));
    pass_two(&ctx, &mut a, &mut b, vec![]);
    focus(Id::unique("a"));
    pass_two(&ctx, &mut a, &mut b, vec![]);

    let (interrupted, focused) = pass_two(
        &ctx,
        &mut a,
        &mut b,
        vec![Event::Key {
            key: Key::Tab,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Modifiers::NONE,
        }],
    );

    assert_eq!(focused, Some(Id::unique("b")), "Tab should move the focus");
    assert!(
        interrupted,
        "moving the focus to another TextEdit must interrupt the IME composition"
    );
}
