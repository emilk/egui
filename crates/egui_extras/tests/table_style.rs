use egui::{Margin, vec2};
use egui_extras::{Column, TableBuilder};

/// The outer cell margins only take up space on the axes where `edge_margin` is on.
#[test]
fn table_edge_margin() {
    let size = |edge_margin: egui::Vec2b| {
        let ctx = egui::Context::default();
        let mut size = egui::Vec2::ZERO;
        let output = ctx.run_ui(Default::default(), |ui| {
            let top_left = ui.cursor().min;
            TableBuilder::new(ui)
                .edge_margin(edge_margin)
                .column(Column::exact(100.0))
                .vscroll(false)
                .body(|mut body| {
                    body.row(20.0, |mut row| {
                        row.col(|ui| {
                            ui.label("x");
                        });
                    });
                });
            size = ui.min_rect().max - top_left;
        });
        output.drop_without_applying_deltas();
        size
    };

    let margin = egui::style::TableStyle::default().cell_margin.sum();
    let cells = vec2(100.0, 20.0);
    assert_eq!(size(egui::Vec2b::TRUE), cells + margin);
    assert_eq!(size(egui::Vec2b::FALSE), cells);
    assert_eq!(
        size(egui::Vec2b::new(false, true)),
        cells + vec2(0.0, margin.y)
    );
}

/// [`TableBuilder::cell_margin`] overrides [`egui::style::TableStyle::cell_margin`].
#[test]
fn table_cell_margin() {
    let ctx = egui::Context::default();
    let mut size = egui::Vec2::ZERO;
    let output = ctx.run_ui(Default::default(), |ui| {
        let top_left = ui.cursor().min;
        TableBuilder::new(ui)
            .cell_margin(Margin::symmetric(5, 0))
            .column(Column::exact(100.0))
            .vscroll(false)
            .body(|mut body| {
                body.row(20.0, |mut row| {
                    row.col(|ui| {
                        ui.label("x");
                    });
                });
            });
        size = ui.min_rect().max - top_left;
    });
    output.drop_without_applying_deltas();
    assert_eq!(size, vec2(110.0, 20.0));
}

/// Tables ignore `item_spacing`, also between the header and the body.
#[test]
fn no_item_spacing_below_header() {
    let ctx = egui::Context::default();
    let mut height = 0.0;
    let output = ctx.run_ui(Default::default(), |ui| {
        ui.spacing_mut().item_spacing = vec2(10.0, 10.0);
        let top = ui.cursor().top();
        TableBuilder::new(ui)
            .cell_margin(Margin::ZERO)
            .column(Column::exact(100.0))
            .vscroll(false)
            .header(20.0, |mut header| {
                header.col(|_| {});
            })
            .body(|mut body| {
                body.row(20.0, |mut row| {
                    row.col(|_| {});
                });
            });
        height = ui.min_rect().bottom() - top;
    });
    output.drop_without_applying_deltas();
    assert_eq!(height, 40.0);
}

/// A last [`Column::remainder`] fills the rest of the width, and no more.
#[test]
fn remainder_column_fits_in_resizable_table() {
    let ctx = egui::Context::default();
    let mut available_width = 0.0;
    let mut table_width = 0.0;
    for _ in 0..3 {
        let output = ctx.run_ui(Default::default(), |ui| {
            available_width = ui.available_width();
            let left = ui.cursor().left();
            TableBuilder::new(ui)
                .resizable(true)
                .column(Column::exact(100.0))
                .column(Column::remainder())
                .vscroll(false)
                .body(|mut body| {
                    body.row(20.0, |mut row| {
                        row.col(|_| {});
                        row.col(|_| {});
                    });
                });
            table_width = ui.min_rect().right() - left;
        });
        output.drop_without_applying_deltas();
        assert!(
            table_width <= available_width,
            "{table_width} > {available_width}"
        );
    }
}
