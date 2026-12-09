//! Regression test for <https://github.com/emilk/egui/issues/5351>.

use egui::{Context, RawInput, Window};

fn pass(ctx: &Context, mut open: Option<&mut bool>, draw: bool) -> Option<egui::LayerId> {
    let mut top = None;
    let output = ctx.run_pass(RawInput::default(), |ctx| {
        if draw {
            let mut window = Window::new("test window");
            if let Some(open) = open.as_deref_mut() {
                window = window.open(open);
            }
            window.show(ctx, |ui| {
                ui.label("hello");
            });
        }
        top = ctx.top_layer_id();
    });
    output.drop_without_applying_deltas();
    top
}

#[test]
fn top_layer_id_ignores_windows_that_are_no_longer_drawn() {
    let ctx = Context::default();

    let shown = pass(&ctx, None, true);
    assert!(shown.is_some(), "a drawn window should be the top layer");

    // One more pass with the window drawn, so it is fully visible.
    assert_eq!(pass(&ctx, None, true), shown);

    // Stop drawing the window: it should stop being reported as the top layer.
    assert!(
        pass(&ctx, None, false).is_some(),
        "still visible one pass later"
    );
    assert_eq!(
        pass(&ctx, None, false),
        None,
        "hidden window reported as top layer"
    );
}

#[test]
fn top_layer_id_ignores_windows_closed_through_open() {
    let ctx = Context::default();
    let mut open = true;

    let shown = pass(&ctx, Some(&mut open), true);
    assert!(shown.is_some(), "a drawn window should be the top layer");

    open = false;
    let mut top = Some(shown.unwrap());
    for _ in 0..120 {
        let next = pass(&ctx, Some(&mut open), true);
        if next.is_none() {
            top = None;
            break;
        }
        top = next;
    }
    assert_eq!(top, None, "closed window still reported as top layer");
}
