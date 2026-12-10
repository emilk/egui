//! A closing [`egui::Window`] is still painted while it fades out,
//! but it must not keep receiving input.

use egui::{Context, Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, Window, vec2};

fn screen_rect() -> Rect {
    Rect::from_min_size(Pos2::ZERO, vec2(800.0, 600.0))
}

fn pointer_button(pos: Pos2, pressed: bool) -> Event {
    Event::PointerButton {
        pos,
        button: PointerButton::Primary,
        pressed,
        modifiers: Modifiers::NONE,
    }
}

/// Show one frame. Returns whether the window was shown,
/// and updates the click counter and the button rect through the given references.
fn run_frame(
    ctx: &Context,
    events: Vec<Event>,
    open: &mut bool,
    clicks: &mut u32,
    button_rect: &mut Rect,
) -> bool {
    let input = RawInput {
        screen_rect: Some(screen_rect()),
        events,
        ..Default::default()
    };
    let mut shown = false;
    let output = ctx.run_ui(input, |ui| {
        shown = Window::new("Window")
            .id(Id::unique("window-fade-out"))
            .default_pos([100.0, 100.0])
            .open(open)
            .show(ui.ctx(), |ui| {
                let response = ui.button("Click me");
                if response.clicked() {
                    *clicks += 1;
                }
                *button_rect = response.rect;
            })
            .is_some();
    });
    output.drop_without_applying_deltas();
    shown
}

/// Click at `pos`, running the press and the release in separate frames.
fn click(ctx: &Context, pos: Pos2, open: &mut bool, clicks: &mut u32, button_rect: &mut Rect) {
    run_frame(
        ctx,
        vec![Event::PointerMoved(pos)],
        open,
        clicks,
        button_rect,
    );
    run_frame(
        ctx,
        vec![pointer_button(pos, true)],
        open,
        clicks,
        button_rect,
    );
    run_frame(
        ctx,
        vec![pointer_button(pos, false)],
        open,
        clicks,
        button_rect,
    );
    run_frame(ctx, vec![], open, clicks, button_rect);
}

#[test]
fn closing_window_does_not_receive_clicks_while_fading_out() {
    let ctx = Context::default();
    let mut open = true;
    let mut clicks = 0;
    let mut button_rect = Rect::NOTHING;
    for _ in 0..4 {
        run_frame(&ctx, vec![], &mut open, &mut clicks, &mut button_rect);
    }

    // While the window is open, its button is clickable.
    click(
        &ctx,
        button_rect.center(),
        &mut open,
        &mut clicks,
        &mut button_rect,
    );
    assert_eq!(
        clicks, 1,
        "the button should be clickable while the window is open"
    );
    clicks = 0;

    // Close the window, and keep clicking its button while the window fades out.
    open = false;
    let mut still_shown = false;
    for _ in 0..10 {
        still_shown |= run_frame(&ctx, vec![], &mut open, &mut clicks, &mut button_rect);
        click(
            &ctx,
            button_rect.center(),
            &mut open,
            &mut clicks,
            &mut button_rect,
        );
    }

    assert!(
        still_shown,
        "the window should still be painted while it fades out"
    );
    assert_eq!(
        clicks, 0,
        "a closing window must not receive clicks while it fades out"
    );
}
