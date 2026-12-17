use egui::{Context, Event, Id, Key, Modifiers, PointerButton, Pos2, RawInput, Slider, TextEdit};

fn key(key: Key) -> Event {
    Event::Key {
        key,
        physical_key: Some(key),
        pressed: true,
        repeat: false,
        modifiers: Modifiers::NONE,
    }
}

#[test]
fn forward_tab_splits_input_between_slider_and_text_edit() {
    let ctx = Context::default();
    let mut volume = 1.0;
    let mut label = String::new();
    let label_id = Id::unique("label");
    let mut frame = |events| {
        let mut value_position = Pos2::ZERO;
        ctx.run_ui(
            RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                let width = ui.spacing().slider_width;
                let spacing = ui.spacing().item_spacing.x;
                let slider = ui.add(Slider::new(&mut volume, 0.0..=1.0));
                value_position = Pos2::new(
                    slider.rect.left() + width + spacing + 8.0,
                    slider.rect.center().y,
                );
                ui.add(TextEdit::singleline(&mut label).id(label_id));
            },
        )
        .textures_delta
        .clear();
        value_position
    };
    let pos = frame(vec![]);
    let mouse = |pressed| Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    };
    frame(vec![Event::PointerMoved(pos), mouse(true)]);
    frame(vec![mouse(false)]);
    frame(vec![]);
    frame(vec![Event::Text("0.".into())]);
    frame(vec![
        Event::Text("5".into()),
        key(Key::Tab),
        Event::Text("9".into()),
    ]);
    assert_eq!(
        volume, 0.5,
        "the slider should receive only the digit before Tab"
    );
    assert_eq!(
        label, "9",
        "the text edit should receive only the digit after Tab"
    );
    assert_eq!(ctx.memory(|mem| mem.focused()), Some(label_id));
}

#[test]
fn forward_tab_splits_input_between_text_edits() {
    let ctx = Context::default();
    let mut first = String::new();
    let mut second = String::new();
    let first_id = Id::unique("first");
    let second_id = Id::unique("second");
    ctx.memory_mut(|mem| mem.request_focus(first_id));
    ctx.run_ui(
        RawInput {
            events: vec![
                Event::Text("a".into()),
                key(Key::Tab),
                Event::Text("b".into()),
            ],
            ..Default::default()
        },
        |ui| {
            ui.add(TextEdit::singleline(&mut first).id(first_id));
            ui.add(TextEdit::singleline(&mut second).id(second_id));
        },
    )
    .textures_delta
    .clear();
    assert_eq!(first, "a");
    assert_eq!(second, "b");
    assert_eq!(ctx.memory(|mem| mem.focused()), Some(second_id));
}

#[test]
fn forward_tab_keeps_activation_with_the_button_that_owned_the_key() {
    for tab_first in [false, true] {
        let ctx = Context::default();
        let mut first_clicked = false;
        let mut second_clicked = false;
        let mut frame = |events, request_focus| {
            ctx.run_ui(
                RawInput {
                    events,
                    ..Default::default()
                },
                |ui| {
                    let first = ui.button("First");
                    if request_focus {
                        first.request_focus();
                    }
                    first_clicked = first.clicked();
                    second_clicked = ui.button("Second").clicked();
                },
            )
            .textures_delta
            .clear();
        };
        frame(vec![], true);
        let mut events = vec![key(Key::Enter), key(Key::Tab)];
        if tab_first {
            events.reverse();
        }
        frame(events, false);
        assert_eq!(first_clicked, !tab_first);
        assert_eq!(second_clicked, tab_first);
    }
}

#[test]
fn consuming_navigation_tab_keeps_the_text_boundary() {
    let ctx = Context::default();
    let first_id = Id::unique("first");
    let mut first = String::new();
    let mut second = String::new();
    ctx.memory_mut(|mem| mem.request_focus(first_id));
    ctx.run_ui(
        RawInput {
            events: vec![
                key(Key::F1),
                Event::Text("a".into()),
                key(Key::Tab),
                Event::Text("b".into()),
            ],
            ..Default::default()
        },
        |ui| {
            assert!(ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::F1)));
            assert!(ui.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Tab)));
            ui.add(TextEdit::singleline(&mut first).id(first_id));
            ui.text_edit_singleline(&mut second);
        },
    )
    .textures_delta
    .clear();
    assert_eq!(first, "a");
    assert_eq!(second, "b");
}
