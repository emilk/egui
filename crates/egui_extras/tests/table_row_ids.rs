//! Cell ids and hover state must stay unique when mixing [`TableBody::row`]
//! with [`TableBody::rows`] or [`TableBody::heterogeneous_rows`].

use egui::{Color32, Context, Event, Pos2, RawInput, Rect, Sense, Shape, pos2, vec2};
use egui_extras::{Column, TableBuilder};

/// The response of a cell belongs to its own row, also when a manual row precedes virtualized rows.
#[test]
fn mixed_row_and_rows_have_unique_cell_ids() {
    let ctx = Context::default();
    let mut manual = Rect::NOTHING;
    let mut virtualized = Rect::NOTHING;
    for _ in 0..3 {
        let output = ctx.run_ui(Default::default(), |ui| {
            TableBuilder::new(ui)
                .column(Column::exact(100.0))
                .vscroll(false)
                .body(|mut body| {
                    body.row(20.0, |mut row| {
                        manual = row.col(|_| {}).1.rect;
                    });
                    body.rows(20.0, 1, |mut row| {
                        virtualized = row.col(|_| {}).1.rect;
                    });
                });
        });
        output.drop_without_applying_deltas();
    }
    assert!(
        manual.bottom() <= virtualized.top(),
        "the manual row cell is at {manual:?}, overlapping the virtualized row cell at {virtualized:?}: both rows share one cell id"
    );
}

/// Hovering the first virtualized row only highlights that row, not the manual row before it.
#[test]
fn hover_highlight_is_not_shared_between_row_and_rows() {
    const HOVER: Color32 = Color32::RED;
    let ctx = Context::default();
    let pointer = pos2(10.0, 30.0); // inside the first row added by `rows`
    let mut hovered_rows = 0;
    for frame in 0..5 {
        let input = RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300.0, 200.0))),
            events: if frame == 1 {
                vec![Event::PointerMoved(pointer)]
            } else {
                Vec::new()
            },
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            ui.visuals_mut().table.hovered_row_fill = Some(HOVER);
            TableBuilder::new(ui)
                .sense(Sense::click())
                .column(Column::exact(100.0))
                .vscroll(false)
                .body(|mut body| {
                    body.row(20.0, |mut row| {
                        row.col(|_| {});
                    });
                    body.rows(20.0, 1, |mut row| {
                        row.col(|_| {});
                    });
                });
        });
        hovered_rows = output
            .shapes
            .iter()
            .filter(|s| matches!(&s.shape, Shape::Rect(r) if r.fill == HOVER))
            .count();
        output.drop_without_applying_deltas();
    }
    assert_eq!(
        hovered_rows, 1,
        "expected only the row under the pointer to be highlighted"
    );
}
