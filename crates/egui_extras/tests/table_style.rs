use egui::{Color32, CornerRadius, Margin, Stroke, vec2};
use egui_extras::{Column, TableBuilder};
use egui_kittest::Harness;

/// A table that uses every field of [`egui::style::TableStyle`].
#[test]
fn styled_table() {
    let mut harness = Harness::builder()
        .with_size(vec2(180.0, 160.0))
        .with_pixels_per_point(2.0)
        .build_ui(|ui| {
            let table = &mut ui.visuals_mut().table;
            table.striped = true;
            table.header_fill = Color32::from_rgb(40, 40, 80);
            table.selected_row_fill = Some(Color32::from_rgb(0, 80, 0));
            table.outer_stroke = Stroke::new(1.0, Color32::RED);
            table.corner_radius = CornerRadius::same(4);
            table.header_stroke = Stroke::new(1.0, Color32::YELLOW);
            table.row_stroke = Stroke::new(1.0, Color32::GRAY);
            table.column_stroke = Stroke::new(1.0, Color32::LIGHT_BLUE);
            table.cell_margin = Margin::symmetric(6, 2);
            table_ui(ui);
        });
    harness.snapshot("table_style");
}

fn table_ui(ui: &mut egui::Ui) {
    TableBuilder::new(ui)
        .cell_layout(egui::Layout::left_to_right(egui::Align::Center))
        .columns(Column::auto(), 3)
        .vscroll(false)
        .header(20.0, |mut header| {
            for name in ["Name", "Kind", "Size"] {
                header.col(|ui| {
                    ui.strong(name);
                });
            }
        })
        .body(|body| {
            body.rows(20.0, 4, |mut row| {
                let index = row.index();
                row.set_selected(index == 2);
                for text in [
                    format!("row {index}"),
                    "file".to_owned(),
                    "42 kB".to_owned(),
                ] {
                    row.col(|ui| {
                        ui.label(text);
                    });
                }
            });
        });
}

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

/// The lines between the cells take up space.
#[test]
fn line_width_takes_up_space() {
    let size = |line_width: f32| {
        let ctx = egui::Context::default();
        let mut size = egui::Vec2::ZERO;
        let output = ctx.run_ui(Default::default(), |ui| {
            let table = &mut ui.visuals_mut().table;
            table.header_stroke = Stroke::new(line_width, Color32::RED);
            table.row_stroke = Stroke::new(line_width, Color32::RED);
            table.column_stroke = Stroke::new(line_width, Color32::RED);
            let top_left = ui.cursor().min;
            TableBuilder::new(ui)
                .columns(Column::exact(100.0), 2)
                .vscroll(false)
                .header(20.0, |mut header| {
                    header.col(|_| {});
                    header.col(|_| {});
                })
                .body(|body| {
                    body.rows(20.0, 3, |mut row| {
                        row.col(|_| {});
                        row.col(|_| {});
                    });
                });
            size = ui.min_rect().max - top_left;
        });
        output.drop_without_applying_deltas();
        size
    };

    // One column line, one header line, and two row lines:
    assert_eq!(size(3.0) - size(0.0), vec2(3.0, 9.0));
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

/// There is a row line between every two adjacent rows, also when mixing `row` and `rows`.
#[test]
fn row_lines_when_mixing_row_and_rows() {
    let ctx = egui::Context::default();
    let mut tops = vec![];
    let output = ctx.run_ui(Default::default(), |ui| {
        ui.visuals_mut().table.row_stroke = Stroke::new(3.0, Color32::RED);
        let table_top = ui.cursor().top();
        let mut add_row = |mut row: egui_extras::TableRow<'_, '_>| {
            row.col(|ui| tops.push(ui.max_rect().top() - table_top));
        };
        TableBuilder::new(ui)
            .cell_margin(Margin::ZERO)
            .column(Column::exact(100.0))
            .vscroll(false)
            .body(|mut body| {
                body.row(20.0, &mut add_row);
                body.row(20.0, &mut add_row);
                body.rows(20.0, 2, add_row);
            });
    });
    output.drop_without_applying_deltas();
    assert_eq!(tops, [0.0, 23.0, 46.0, 69.0]);
}

/// The row lines are between the rows, and the column lines between the cells of a row.
#[test]
fn lines_are_between_rows_and_cells() {
    let ctx = egui::Context::default();
    let mut row_rects = vec![];
    let mut cell_rects = vec![];
    // The responses know their rects from the second frame on:
    for _ in 0..2 {
        row_rects.clear();
        cell_rects.clear();
        let output = ctx.run_ui(Default::default(), |ui| {
            ui.visuals_mut().table.row_stroke = Stroke::new(3.0, Color32::RED);
            ui.visuals_mut().table.column_stroke = Stroke::new(5.0, Color32::RED);
            TableBuilder::new(ui)
                .cell_margin(Margin::same(1))
                .columns(Column::exact(100.0), 2)
                .vscroll(false)
                .body(|mut body| {
                    for _ in 0..2 {
                        body.row(20.0, |mut row| {
                            cell_rects.push(row.col(|_| {}).1.rect);
                            row.col(|_| {});
                            row_rects.push(row.response().rect);
                        });
                    }
                });
        });
        output.drop_without_applying_deltas();
    }

    // Outer sizes: the inner size plus the cell margin.
    assert_eq!(cell_rects[0].size(), vec2(102.0, 22.0));
    assert_eq!(row_rects[0].size(), vec2(102.0 + 5.0 + 102.0, 22.0));
    assert_eq!(row_rects[1].size(), row_rects[0].size());
    assert_eq!(row_rects[1].top() - row_rects[0].bottom(), 3.0);
}

#[test]
fn heterogeneous_row_line_at_top_of_viewport() {
    let stroke = Stroke::new(4.0, Color32::RED);
    let mut harness = Harness::builder()
        .with_size(vec2(100.0, 60.0))
        .build_ui(move |ui| {
            ui.visuals_mut().table.row_stroke = stroke;
            TableBuilder::new(ui)
                .cell_margin(Margin::ZERO)
                .column(Column::exact(50.0))
                .vertical_scroll_offset(22.0) // Halfway through the first separator.
                .body(|body| {
                    body.heterogeneous_rows([20.0, 30.0, 40.0, 50.0].into_iter(), |mut row| {
                        row.col(|_| {});
                    });
                });
        });
    harness.run();
    assert!(harness.output().shapes.iter().any(|s| matches!(s.shape,
        egui::Shape::LineSegment { points, stroke: line } if line == stroke && points[0].y == s.clip_rect.top()
    )));
}

/// A transparent separator still reserves its width.
#[test]
fn transparent_separator_reserves_space_without_painting() {
    let stroke = Stroke::new(5.0, Color32::TRANSPARENT);
    let mut gap = 0.0;
    let output = egui::Context::default().run_ui(Default::default(), |ui| {
        ui.visuals_mut().table.column_stroke = stroke;
        TableBuilder::new(ui)
            .columns(Column::exact(20.0), 2)
            .cell_margin(Margin::ZERO)
            .vscroll(false)
            .body(|mut body| {
                body.row(10.0, |mut row| {
                    let mut left = egui::Rect::NOTHING;
                    row.col(|ui| left = ui.max_rect());
                    row.col(|ui| gap = ui.max_rect().left() - left.right());
                });
            });
    });
    let painted = output.shapes.iter().any(
        |s| matches!(s.shape, egui::Shape::LineSegment { stroke: line, .. } if line == stroke),
    );
    output.drop_without_applying_deltas();
    assert_eq!(gap, stroke.width);
    assert!(!painted);
}
