/// A grid in a cell of another grid keeps its size from frame to frame.
#[test]
fn nested_grid_does_not_grow() {
    let ctx = egui::Context::default();
    let mut nested_rect = egui::Rect::NOTHING;
    let mut nested_rects = vec![];
    for _ in 0..4 {
        let output = ctx.run_ui(Default::default(), |ui| {
            egui::Grid::new("parent").show(ui, |ui| {
                nested_rect = egui::Grid::new("nested")
                    .show(ui, |ui| {
                        ui.label("a");
                        ui.label("b");
                        ui.end_row();
                    })
                    .response
                    .rect;
                ui.end_row();
            });
        });
        output.drop_without_applying_deltas();
        nested_rects.push(nested_rect);
    }

    assert!(
        nested_rects.windows(2).skip(1).all(|w| w[0] == w[1]),
        "{nested_rects:?}"
    );
}

/// The outer cell margins only take up space on the axes where `edge_margin` is on.
#[test]
fn grid_edge_margin() {
    let size = |edge_margin: Option<egui::Vec2b>| {
        let ctx = egui::Context::default();
        let mut size = egui::Vec2::ZERO;
        for _ in 0..2 {
            let output = ctx.run_ui(Default::default(), |ui| {
                let top_left = ui.cursor().min;
                let mut grid = egui::Grid::new("grid")
                    .min_col_width(0.0)
                    .min_row_height(0.0);
                if let Some(edge_margin) = edge_margin {
                    grid = grid.edge_margin(edge_margin);
                }
                grid.show(ui, |ui| {
                    ui.allocate_space(egui::vec2(30.0, 10.0));
                    ui.allocate_space(egui::vec2(30.0, 10.0));
                    ui.end_row();
                });
                size = ui.min_rect().max - top_left;
            });
            output.drop_without_applying_deltas();
        }
        size
    };

    let margin = egui::Style::default().spacing.item_spacing; // Half of it on each side of a cell
    let cells = egui::vec2(60.0, 10.0);
    let inner = egui::vec2(margin.x, 0.0); // Between the two columns
    let default = size(None);
    assert_eq!(default, cells + inner);
    assert_eq!(size(Some(egui::Vec2b::FALSE)), default);
    assert_eq!(
        size(Some(egui::Vec2b::new(false, true))),
        cells + egui::vec2(inner.x, margin.y)
    );
    assert_eq!(size(Some(egui::Vec2b::TRUE)), cells + inner + margin);
}

/// `Grid::spacing` keeps the total space between cells, also when it is odd.
#[test]
fn grid_spacing_keeps_odd_totals() {
    let ctx = egui::Context::default();
    let mut size = egui::Vec2::ZERO;
    for _ in 0..2 {
        let output = ctx.run_ui(Default::default(), |ui| {
            let top_left = ui.cursor().min;
            egui::Grid::new("grid")
                .spacing(egui::vec2(9.0, 3.0))
                .min_col_width(0.0)
                .min_row_height(0.0)
                .show(ui, |ui| {
                    ui.allocate_space(egui::vec2(30.0, 10.0));
                    ui.allocate_space(egui::vec2(30.0, 10.0));
                    ui.end_row();
                    ui.allocate_space(egui::vec2(30.0, 10.0));
                    ui.end_row();
                });
            size = ui.min_rect().max - top_left;
        });
        output.drop_without_applying_deltas();
    }
    assert_eq!(size, egui::vec2(30.0 + 9.0 + 30.0, 10.0 + 3.0 + 10.0));
}

/// A grid uses the `item_spacing` of the `Ui` it is in.
#[test]
fn grid_follows_local_item_spacing() {
    let ctx = egui::Context::default();
    let mut size = egui::Vec2::ZERO;
    for _ in 0..2 {
        let output = ctx.run_ui(Default::default(), |ui| {
            ui.spacing_mut().item_spacing = egui::vec2(6.0, 0.0);
            let top_left = ui.cursor().min;
            egui::Grid::new("grid")
                .min_col_width(0.0)
                .min_row_height(0.0)
                .show(ui, |ui| {
                    ui.allocate_space(egui::vec2(30.0, 10.0));
                    ui.allocate_space(egui::vec2(30.0, 10.0));
                    ui.end_row();
                    ui.allocate_space(egui::vec2(30.0, 10.0));
                    ui.end_row();
                });
            size = ui.min_rect().max - top_left;
        });
        output.drop_without_applying_deltas();
    }
    assert_eq!(size, egui::vec2(30.0 + 6.0 + 30.0, 10.0 + 10.0));
}

/// The last column gets all of `max_col_width`, like the other columns.
#[test]
fn grid_last_column_gets_max_col_width() {
    let ctx = egui::Context::default();
    let mut widths = [0.0; 2];
    for _ in 0..2 {
        let output = ctx.run_ui(Default::default(), |ui| {
            egui::Grid::new("grid")
                .num_columns(2)
                .max_col_width(50.0)
                .show(ui, |ui| {
                    for width in &mut widths {
                        *width = ui.available_width();
                        ui.label("x");
                    }
                    ui.end_row();
                });
        });
        output.drop_without_applying_deltas();
    }
    assert_eq!(widths, [50.0, 50.0]);
}
