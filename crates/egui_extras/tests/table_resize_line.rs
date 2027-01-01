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

#[test]
fn last_resize_line_follows_the_outline_without_edge_margins() {
    let ctx = egui::Context::default();
    let mut cell = egui::Rect::NOTHING;
    let resize_stroke = Stroke::new(1.0, Color32::GREEN);
    let output = ctx.run_ui(Default::default(), |ui| {
        ui.visuals_mut().table.resize_stroke = Some(resize_stroke);
        ui.visuals_mut().table.outer_stroke = Stroke::new(2.0, Color32::RED);
        TableBuilder::new(ui)
            .cell_margin(egui::Margin::same(6))
            .edge_margin(false)
            .column(Column::initial(50.0).resizable(true))
            .vscroll(false)
            .body(|mut body| {
                body.row(20.0, |mut row| {
                    row.col(|ui| cell = ui.max_rect());
                });
            });
    });
    let line = output.shapes.iter().find_map(|s| match s.shape {
        egui::Shape::LineSegment { points, stroke } if stroke == resize_stroke => Some(points),
        _ => None,
    });
    output.drop_without_applying_deltas();
    assert_eq!(line, Some([cell.right_top(), cell.right_bottom()]));
}

/// While dragging a column divider, the header, body cells, trailing remainder column,
/// and painted resize line must all move together on the same frame (no 1-frame lag).
#[test]
fn dragging_column_resize_updates_header_body_and_line_on_same_frame() {
    let ctx = egui::Context::default();
    let resize_stroke = Stroke::new(1.0, Color32::GREEN);
    let active_stroke = Stroke::new(2.0, ACTIVE);
    let screen = egui::Rect::from_min_size(egui::Pos2::ZERO, vec2(400.0, 200.0));

    struct FrameRects {
        header: [egui::Rect; 3],
        body: [egui::Rect; 3],
        active_line_x: Option<f32>,
    }

    let run = |events: Vec<egui::Event>| -> FrameRects {
        let mut rects = FrameRects {
            header: [egui::Rect::NOTHING; 3],
            body: [egui::Rect::NOTHING; 3],
            active_line_x: None,
        };
        let input = egui::RawInput {
            screen_rect: Some(screen),
            events,
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            ui.visuals_mut().table.resize_stroke = Some(resize_stroke);
            ui.visuals_mut().widgets.active.fg_stroke = active_stroke;
            TableBuilder::new(ui)
                .resizable(true)
                .column(Column::initial(80.0).clip(true))
                .column(Column::initial(80.0).clip(true))
                .column(Column::remainder().clip(true))
                .vscroll(false)
                .header(20.0, |mut header| {
                    for slot in &mut rects.header {
                        header.col(|ui| *slot = ui.max_rect());
                    }
                })
                .body(|mut body| {
                    body.row(20.0, |mut row| {
                        for slot in &mut rects.body {
                            row.col(|ui| *slot = ui.max_rect());
                        }
                    });
                });
        });
        rects.active_line_x = output.shapes.iter().find_map(|s| match s.shape {
            egui::Shape::LineSegment { points, stroke } if stroke == active_stroke => {
                Some(points[0].x)
            }
            _ => None,
        });
        output.drop_without_applying_deltas();
        rects
    };

    for _ in 0..3 {
        run(vec![]);
    }
    let initial = run(vec![]);
    let margin_x = ctx.global_style().visuals.table.cell_margin.sum().x;
    let sep_w = resize_stroke.width;
    let start_line_x = initial.body[0].right() + 0.5 * margin_x + 0.5 * sep_w;
    let y = initial.body[0].center().y;
    let start = egui::pos2(start_line_x, y);

    run(vec![egui::Event::PointerMoved(start)]);
    run(vec![egui::Event::PointerButton {
        pos: start,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);

    // Drag right in steps and verify header, body, neighbor, remainder, and resize line
    // stay aligned on the exact same frame as each pointer move.
    let initial_total_right = initial.body[2].right();
    for delta in [12.0_f32, 25.0, 31.0, 18.0] {
        let target = egui::pos2(start_line_x + delta, y);
        let dragged = run(vec![egui::Event::PointerMoved(target)]);
        let expected_col0_w = 80.0 + delta;
        assert!(
            (dragged.header[0].width() - expected_col0_w).abs() < 1.0,
            "header col 0 lagged on delta={delta}: got {}, expected {expected_col0_w}",
            dragged.header[0].width()
        );
        assert!(
            (dragged.body[0].width() - expected_col0_w).abs() < 1.0,
            "body col 0 lagged on delta={delta}: got {}, expected {expected_col0_w}",
            dragged.body[0].width()
        );
        assert!(
            (dragged.body[1].left() - (initial.body[1].left() + delta)).abs() < 1.0,
            "neighbor col 1 lagged on delta={delta}: got {}, expected {}",
            dragged.body[1].left(),
            initial.body[1].left() + delta
        );
        assert!(
            (dragged.body[2].right() - initial_total_right).abs() < 1.0,
            "trailing remainder col 2 lagged on delta={delta}: right={}, expected {initial_total_right}",
            dragged.body[2].right()
        );
        let expected_line_x = dragged.body[0].right() + 0.5 * margin_x + 0.5 * sep_w;
        assert!(
            dragged
                .active_line_x
                .is_some_and(|lx| (lx - expected_line_x).abs() < 1.0),
            "resize line detached from col 0 boundary on delta={delta}: line={:?}, expected={expected_line_x}",
            dragged.active_line_x
        );
    }

    run(vec![egui::Event::PointerButton {
        pos: egui::pos2(start_line_x + 18.0, y),
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);
}
