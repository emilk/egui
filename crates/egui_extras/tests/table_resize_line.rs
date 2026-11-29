use core::cell::Cell;
use std::rc::Rc;

use egui::{Color32, Stroke, vec2};
use egui_extras::{Column, TableBuilder};
use egui_kittest::Harness;

const ACTIVE: Color32 = Color32::RED;

/// A resize line is highlighted as active from the moment it is pressed,
/// before egui knows whether the press is a click or a drag.
#[test]
fn pressed_resize_line_is_active() {
    let line_pos = Rc::new(Cell::new(egui::Pos2::ZERO));
    let mut harness = Harness::builder().with_size(vec2(200.0, 60.0)).build_ui({
        let line_pos = Rc::clone(&line_pos);
        move |ui| {
            // 2 wide, so that it covers whole pixels:
            ui.visuals_mut().widgets.active.fg_stroke = Stroke::new(2.0, ACTIVE);
            ui.spacing_mut().item_spacing = vec2(0.0, 0.0);

            // On the resize line after the first column: after its margins,
            // in the middle of the gap between the columns.
            let visuals = ui.visuals();
            let line_x = 50.0
                + visuals.table.cell_margin.sum().x
                + 0.5 * visuals.table_resize_stroke().width;
            line_pos.set(ui.cursor().min + vec2(line_x, 10.0));

            TableBuilder::new(ui)
                .resizable(true)
                .columns(Column::exact(50.0), 2)
                .vscroll(false)
                .body(|mut body| {
                    body.row(20.0, |mut row| {
                        row.col(|_| {});
                        row.col(|_| {});
                    });
                });
        }
    });
    harness.run();

    let line_pos = line_pos.get();
    harness.hover_at(line_pos);
    harness.event(egui::Event::PointerButton {
        pos: line_pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: Default::default(),
    });
    harness.run();

    // Above the pointer, which the harness also paints:
    let pixel_pos = line_pos - vec2(0.0, 6.0);
    let image = harness.render().expect("failed to render");
    let pixel = image.get_pixel(pixel_pos.x as u32, pixel_pos.y as u32);
    assert_eq!(pixel.0, ACTIVE.to_array());
}
