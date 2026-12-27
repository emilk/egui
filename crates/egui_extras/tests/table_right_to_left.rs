use egui::{
    CentralPanel, Color32, Context, Event, PointerButton, Pos2, RawInput, Rect, Stroke, pos2, vec2,
};
use egui_extras::{Column, TableBuilder};

fn resize_stroke() -> Stroke {
    Stroke::new(2.0, Color32::GREEN)
}

#[derive(Default)]
struct Snapshot {
    header: Vec<Rect>,
    body: Vec<Rect>,
    /// Vertical resize lines, from right to left.
    lines: Vec<f32>,
}

fn run(ctx: &Context, time: f64, events: Vec<Event>) -> Snapshot {
    let mut snap = Snapshot::default();
    let output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 300.0))),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ui| {
            CentralPanel::default().show(ui, |ui| {
                ui.visuals_mut().table.resize_stroke = Some(resize_stroke());
                TableBuilder::new(ui)
                    .cell_margin(egui::Margin::same(4))
                    .resizable(true)
                    .column(Column::initial(50.0))
                    .column(Column::initial(50.0))
                    .column(Column::initial(50.0))
                    .vscroll(false)
                    .header(20.0, |mut row| {
                        for _ in 0..3 {
                            row.col(|ui| snap.header.push(ui.max_rect()));
                        }
                    })
                    .body(|mut body| {
                        body.row(20.0, |mut row| {
                            for _ in 0..3 {
                                row.col(|ui| snap.body.push(ui.max_rect()));
                            }
                        });
                    });
            });
        },
    );

    for clipped in &output.shapes {
        if let egui::Shape::LineSegment { points, stroke } = &clipped.shape
            && *stroke == resize_stroke()
            && (points[0].x - points[1].x).abs() < 0.01
            && (points[0].y - points[1].y).abs() > 1.0
        {
            snap.lines.push(points[0].x);
        }
    }
    snap.lines.sort_by(|a, b| b.total_cmp(a));
    snap.lines.dedup_by(|a, b| (*a - *b).abs() < 0.01);

    output.drop_without_applying_deltas();
    snap
}

#[test]
fn table_columns_run_right_to_left() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);

    let _ = run(&ctx, 0.0, vec![]);
    let snap = run(&ctx, 0.1, vec![]);

    assert_eq!(snap.header.len(), 3);
    assert_eq!(snap.body.len(), 3);

    for cells in [&snap.header, &snap.body] {
        // First column is the rightmost one:
        assert!(
            cells[0].center().x > cells[1].center().x && cells[1].center().x > cells[2].center().x,
            "columns should run right to left: {:?}",
            cells.iter().map(|r| r.center().x).collect::<Vec<_>>()
        );
        for cell in cells {
            assert!(
                (cell.width() - 50.0).abs() < 0.6,
                "column width should stay 50: {cell:?}"
            );
        }
        // The first column touches the right side of the panel (minus the 4pt cell margin):
        assert!(
            (cells[0].right() - 388.0).abs() < 0.6,
            "first column should be at the right edge: {:?}",
            cells[0]
        );
    }

    // Header and body columns line up:
    for (header, body) in snap.header.iter().zip(&snap.body) {
        assert!(
            (header.center().x - body.center().x).abs() < 1.0,
            "header and body columns should align: {header:?} vs {body:?}"
        );
    }

    // The resize line after a column sits in the middle of the gap to the next column:
    assert_eq!(snap.lines.len(), 3);
    let expected_divider_0 = f32::midpoint(snap.body[0].left(), snap.body[1].right());
    let expected_divider_1 = f32::midpoint(snap.body[1].left(), snap.body[2].right());
    assert!(
        (snap.lines[0] - expected_divider_0).abs() < 0.6,
        "first divider should be between columns 0 and 1: {} vs {expected_divider_0}",
        snap.lines[0]
    );
    assert!(
        (snap.lines[1] - expected_divider_1).abs() < 0.6,
        "second divider should be between columns 1 and 2: {} vs {expected_divider_1}",
        snap.lines[1]
    );
    // The last column's resize line sits at the left edge of the table (4pt outside its cell):
    assert!(
        (snap.lines[2] - (snap.body[2].left() - 4.0)).abs() < 0.6,
        "last resize line should be on the left: lines {:?}, cells {:?}",
        snap.lines,
        snap.body
    );
}

#[test]
fn dragging_a_right_to_left_column_divider_grows_the_right_column() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);

    let _ = run(&ctx, 0.0, vec![]);
    let snap = run(&ctx, 0.1, vec![]);
    assert_eq!(snap.lines.len(), 3);
    let divider_x = snap.lines[0];
    let y = snap.header[0].center().y;
    let start = pos2(divider_x, y);

    // Press on the divider between the first and second column:
    let _ = run(
        &ctx,
        0.2,
        vec![
            Event::PointerMoved(start),
            Event::PointerButton {
                pos: start,
                button: PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    // Drag it 25 points to the left:
    let _ = run(
        &ctx,
        0.3,
        vec![Event::PointerMoved(pos2(divider_x - 12.0, y))],
    );
    let _ = run(
        &ctx,
        0.4,
        vec![Event::PointerMoved(pos2(divider_x - 25.0, y))],
    );
    let _ = run(
        &ctx,
        0.5,
        vec![Event::PointerButton {
            pos: pos2(divider_x - 25.0, y),
            button: PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    let snap = run(&ctx, 0.6, vec![]);

    // The first (rightmost) column grew by 25, the middle one kept its width:
    assert!(
        (snap.body[0].width() - 75.0).abs() < 0.6,
        "rightmost column should grow: {:?}",
        snap.body[0]
    );
    assert!(
        (snap.body[1].width() - 50.0).abs() < 0.6,
        "middle column should keep its width: {:?}",
        snap.body[1]
    );
    // The divider followed the pointer to the left and stays centered in the gap:
    assert!(
        (snap.lines[0] - (divider_x - 25.0)).abs() < 0.6,
        "divider should move left by 25: {} -> {}",
        divider_x,
        snap.lines[0]
    );
    let expected_divider = f32::midpoint(snap.body[0].left(), snap.body[1].right());
    assert!(
        (snap.lines[0] - expected_divider).abs() < 0.6,
        "divider should be between columns 0 and 1: {} vs {expected_divider}",
        snap.lines[0]
    );
}

fn run_scrolling_table(ctx: &Context, time: f64) -> (Vec<Rect>, Vec<Rect>) {
    let mut header = Vec::new();
    let mut first_row = Vec::new();
    let output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(400.0, 260.0))),
            time: Some(time),
            ..Default::default()
        },
        |ui| {
            CentralPanel::default().show(ui, |ui| {
                ui.visuals_mut().table.cell_margin = egui::Margin::same(4);
                TableBuilder::new(ui)
                    .column(Column::exact(50.0))
                    .column(Column::remainder().clip(true))
                    .header(20.0, |mut row| {
                        for _ in 0..2 {
                            row.col(|ui| header.push(ui.max_rect()));
                        }
                    })
                    .body(|mut body| {
                        for row_index in 0..20 {
                            body.row(20.0, |mut row| {
                                for _ in 0..2 {
                                    row.col(|ui| {
                                        if row_index == 0 {
                                            first_row.push(ui.max_rect());
                                        }
                                    });
                                }
                            });
                        }
                    });
            });
        },
    );
    output.drop_without_applying_deltas();
    (header, first_row)
}

#[test]
fn right_to_left_table_with_scroll_bar_and_remainder_column() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);

    let _ = run_scrolling_table(&ctx, 0.0);
    let (header, body) = run_scrolling_table(&ctx, 0.1);

    assert_eq!(header.len(), 2);
    assert_eq!(body.len(), 2);

    // First column is on the right, the remainder column fills the space to its left:
    assert!((header[0].right() - 388.0).abs() < 0.6, "{header:?}");
    assert!(
        (header[0].width() - 50.0).abs() < 0.6 && (body[0].width() - 50.0).abs() < 0.6,
        "header {header:?}, body {body:?}"
    );
    assert!(
        header[1].width() > 200.0 && body[1].width() > 200.0,
        "remainder column should fill the rest: header {header:?}, body {body:?}"
    );
    assert!(
        header[1].left() < header[0].left() - 100.0,
        "remainder column sits left of the first column: {header:?}"
    );

    // With the default vertical scroll bar the body still lines up with the header:
    for (h, b) in header.iter().zip(&body) {
        assert!(
            (h.left() - b.left()).abs() < 0.6
                && (h.right() - b.right()).abs() < 0.6
                && (h.center().y - b.center().y).abs() > 1.0,
            "header and body columns should align in x: {h:?} vs {b:?}"
        );
    }
}
