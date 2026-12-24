use egui::{Context, Rect};
use egui_extras::{Column, TableBuilder};

/// [`egui_extras::TableBody::rows`] must still fill the view when other rows were added before it.
#[test]
fn rows_after_row_fill_the_view_when_scrolled() {
    for rows_above in [1, 3, 10] {
        let ctx = Context::default();
        let mut view = Rect::NOTHING;
        let mut visible = vec![];
        let mut row_stride = 0.0;
        for _ in 0..3 {
            visible.clear();
            let output = ctx.run_ui(Default::default(), |ui| {
                let table_style = &ui.visuals().table;
                row_stride = 18.0 + table_style.cell_margin.sum().y + table_style.row_stroke.width;

                let output = TableBuilder::new(ui)
                    .column(Column::remainder())
                    .max_scroll_height(200.0)
                    .vertical_scroll_offset(300.0)
                    .body(|mut body| {
                        for _ in 0..rows_above {
                            body.row(18.0, |mut row| {
                                row.col(|_| {});
                            });
                        }
                        body.rows(18.0, 1000, |mut row| {
                            let (rect, _) = row.col(|_| {});
                            visible.push(rect);
                        });
                    });
                view = output.inner_rect;
            });
            output.drop_without_applying_deltas();
        }

        visible.retain(|rect| rect.intersects(view));
        let top = visible.first().map_or(f32::INFINITY, |rect| rect.top());
        let bottom = visible
            .last()
            .map_or(f32::NEG_INFINITY, |rect| rect.bottom());
        assert!(
            top <= view.top() + row_stride && view.bottom() - row_stride <= bottom,
            "{rows_above} rows above: rows cover {top}..{bottom} of the view {:?}",
            view.y_range()
        );
    }
}
