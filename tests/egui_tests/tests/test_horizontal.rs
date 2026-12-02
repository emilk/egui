use egui::{Button, vec2};
use egui_kittest::{Harness, kittest::Queryable as _};

const TALL: f32 = 40.0;

struct State {
    show_tall_button: bool,
    row_height: f32,
}

fn row_ui(ui: &mut egui::Ui, state: &mut State) {
    state.row_height = ui
        .horizontal(|ui| {
            ui.label("Label");
            if state.show_tall_button {
                ui.add(Button::new("Tall").min_size(vec2(0.0, TALL)));
            }
        })
        .response
        .rect
        .height();
}

/// A widget added before a taller one should still be centered in the row,
/// already on the first frame.
#[test]
fn horizontal_centers_widgets_before_a_taller_one() {
    let harness = Harness::new_ui_state(
        row_ui,
        State {
            show_tall_button: true,
            row_height: 0.0,
        },
    );

    let label = harness.get_by_label("Label").rect();
    let button = harness.get_by_label("Tall").rect();
    assert_eq!(button.height(), TALL);
    assert_eq!(label.center().y, button.center().y);
    assert_eq!(harness.state().row_height, TALL);
}

/// The row should shrink back when the taller widget goes away.
#[test]
fn horizontal_shrinks_when_taller_widget_is_removed() {
    let mut harness = Harness::new_ui_state(
        row_ui,
        State {
            show_tall_button: true,
            row_height: 0.0,
        },
    );
    assert_eq!(harness.state().row_height, TALL);

    harness.state_mut().show_tall_button = false;
    harness.run();

    let interact_height = egui::Style::default().spacing.interact_size.y;
    assert_eq!(harness.state().row_height, interact_height);
}
