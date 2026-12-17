use egui::Ui;
use egui_extras::{Size, StripBuilder};

fn button_id(ui: &mut Ui) -> egui::Id {
    let mut id = None;
    StripBuilder::new(ui)
        .size(Size::exact(50.0))
        .horizontal(|mut strip| {
            strip.cell(|ui| {
                id = Some(ui.add(egui::Button::new("button")).id);
            });
        });
    id.expect("the strip cell should have added the button")
}

#[test]
fn strips_in_the_same_ui_get_distinct_cell_ids() {
    let ctx = egui::Context::default();
    let mut sibling_ids = vec![];
    let mut nested_ids = vec![];
    let output = ctx.run_ui(Default::default(), |ui| {
        sibling_ids.push(button_id(ui));
        sibling_ids.push(button_id(ui));

        StripBuilder::new(ui)
            .size(Size::exact(50.0))
            .horizontal(|mut strip| {
                strip.cell(|ui| {
                    nested_ids.push(button_id(ui));
                    nested_ids.push(button_id(ui));
                });
            });
    });
    output.drop_without_applying_deltas();

    assert_ne!(
        sibling_ids[0], sibling_ids[1],
        "sibling strips must not share cell ids"
    );
    assert_ne!(
        nested_ids[0], nested_ids[1],
        "nested strips must not share cell ids"
    );
}
