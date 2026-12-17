//! Regression test for <https://github.com/emilk/egui/issues/9056>.

use core::cell::Cell;
use std::rc::Rc;

use egui::containers::menu::{MenuBar, SubMenuButton};
use egui::emath::TSTransform;
use egui::{Area, Order, Ui};
use egui_kittest::{Harness, kittest::Queryable as _};

#[test]
fn submenu_hover_follows_layer_transform() {
    // `SubMenu` used to compare the global pointer position with rects in the
    // layer's own coordinates, so on a transformed layer the submenu opened
    // when hovering where the button would be without the transform, and not
    // when hovering the button as drawn.
    let layer_id = Rc::new(Cell::new(None));
    let layer_id_2 = Rc::clone(&layer_id);
    let mut harness = Harness::builder()
        .with_size(egui::vec2(600.0, 400.0))
        .build_ui(move |ui: &mut Ui| {
            let area_id = ui.make_persistent_id("transformed_menu_area");
            let response = Area::new(area_id)
                .order(Order::Middle)
                .default_pos(egui::pos2(200.0, 100.0))
                .constrain(false)
                .show(ui.ctx(), |ui| {
                    MenuBar::new().ui(ui, |ui| {
                        SubMenuButton::new("Submenu").ui(ui, |ui| {
                            ui.label("Inside submenu");
                        });
                    });
                });
            layer_id_2.set(Some(response.response.layer_id));
        });
    harness.run();

    let layer_id = layer_id.get().expect("the area should have a layer");
    harness
        .ctx
        .set_transform_layer(layer_id, TSTransform::from_scaling(2.0));
    harness.run();

    let button_rect = harness.get_by_label("Submenu").rect();

    // Hovering where the button would be without the transform must not open the submenu:
    harness.hover_at(button_rect.center());
    harness.run();
    assert!(harness.query_by_label("Inside submenu").is_none());

    // Hovering the button where it is drawn (scaled 2x) must open the submenu:
    harness.hover_at(button_rect.center() * 2.0);
    harness.run();
    assert!(harness.query_by_label("Inside submenu").is_some());
}
