//! Layout of [`Table`] in different parent layouts.

use egui::{Context, Rect};
use egui_extras::{Column, TableBuilder};

/// The table stacks its header above its body, also when the parent layout
/// goes from left to right (as in [`egui::Ui::horizontal`]).
#[test]
fn header_is_above_the_body_in_a_horizontal_layout() {
    let ctx = Context::default();
    let mut header_cell = Rect::NOTHING;
    let mut body_cell = Rect::NOTHING;
    for _ in 0..2 {
        ctx.run_ui(Default::default(), |ui| {
            ui.horizontal(|ui| {
                TableBuilder::new(ui)
                    .column(Column::exact(100.0))
                    .vscroll(false)
                    .header(20.0, |mut header| {
                        header.col(|ui| {
                            header_cell = ui.max_rect();
                        });
                    })
                    .body(|mut body| {
                        body.row(20.0, |mut row| {
                            row.col(|ui| {
                                body_cell = ui.max_rect();
                            });
                        });
                    });
            });
        })
        .drop_without_applying_deltas();
    }

    assert_eq!(
        body_cell.left(),
        header_cell.left(),
        "the body must be below the header, not beside it"
    );
    assert!(
        body_cell.top() >= header_cell.bottom(),
        "body cell {body_cell:?} overlaps the header {header_cell:?}"
    );
}
