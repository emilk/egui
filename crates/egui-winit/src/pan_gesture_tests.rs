use super::*;

/// A display target without a usable display handle: the clipboard falls back to
/// the in-app clipboard, which is all these tests need.
struct NoDisplay;

impl HasDisplayHandle for NoDisplay {
    fn display_handle(
        &self,
    ) -> Result<raw_window_handle::DisplayHandle<'_>, raw_window_handle::HandleError> {
        Err(raw_window_handle::HandleError::Unavailable)
    }
}

fn state() -> State {
    State::new(
        egui::Context::default(),
        ViewportId::ROOT,
        &NoDisplay,
        None,
        None,
        None,
    )
}

fn wheels(state: &State) -> Vec<(egui::MouseWheelUnit, egui::Vec2)> {
    state
        .egui_input()
        .events
        .iter()
        .filter_map(|event| match event {
            egui::Event::MouseWheel { unit, delta, .. } => Some((*unit, *delta)),
            _ => None,
        })
        .collect()
}

/// A non-finite pan delta reaches `WheelState`, which only resets once its
/// accumulated delta is exactly zero: `NaN` never compares equal, so it would
/// stay in `smooth_scroll_delta` for the rest of the run and turn the offset of
/// every `ScrollArea` it is applied to into `NaN` as well.
#[test]
fn pan_gesture_is_only_emitted_for_a_finite_delta() {
    let mut state = state();

    for delta in [
        winit::dpi::PhysicalPosition::new(f32::NAN, 0.0),
        winit::dpi::PhysicalPosition::new(0.0, f32::NAN),
        winit::dpi::PhysicalPosition::new(f32::INFINITY, 0.0),
        winit::dpi::PhysicalPosition::new(f32::NEG_INFINITY, 1.0),
    ] {
        state.on_pan_gesture(1.0, delta, winit::event::TouchPhase::Moved);
    }
    assert_eq!(wheels(&state), Vec::new());

    // A finite delta is in physical pixels and must be converted to points:
    state.on_pan_gesture(
        2.0,
        winit::dpi::PhysicalPosition::new(10.0, -20.0),
        winit::event::TouchPhase::Moved,
    );
    assert_eq!(
        wheels(&state),
        vec![(egui::MouseWheelUnit::Point, egui::vec2(5.0, -10.0))]
    );
}
