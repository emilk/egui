use egui::{Align, Context, Layout, UiBuilder, vec2};
use egui_extras::{Column, TableBuilder};

#[test]
fn clipped_table_sizing_pass() {
    for clip in [false, true] {
        let ctx = Context::default();
        let mut measured_width = 0.0;
        let output = ctx.run_ui(Default::default(), |ui| {
            let mut ui = ui.new_child(UiBuilder::new().sizing_pass());
            TableBuilder::new(&mut ui)
                .cell_layout(Layout::left_to_right(Align::Center))
                .column(Column::exact(100.0).clip(clip))
                .vscroll(false)
                .body(|mut body| {
                    body.row(20.0, |mut row| {
                        let (used, _) = row.col(|ui| {
                            ui.allocate_space(vec2(400.0, 20.0));
                        });
                        // Auto-sizing must still be able to measure the full content.
                        assert_eq!(used.width(), 400.0);
                    });
                });
            measured_width = ui.min_size().x;
        });
        output.drop_without_applying_deltas();
        let margin_x = egui::style::TableStyle::default().cell_margin.sum().x;
        assert_eq!(measured_width, margin_x + if clip { 100.0 } else { 400.0 });
    }
}

#[test]
fn window_with_clipped_table_can_shrink() {
    for clip in [false, true] {
        for (truncate, remainder) in [(false, false), (true, false), (false, true), (true, true)] {
            let ctx = Context::default();
            let mut window_rect = egui::Rect::NOTHING;
            let mut content_width = 0.0;
            let mut frame = |events| {
                let input = egui::RawInput {
                    screen_rect: Some(egui::Rect::from_min_size(
                        egui::Pos2::ZERO,
                        vec2(1000.0, 600.0),
                    )),
                    events,
                    ..Default::default()
                };
                let output = ctx.run_ui(input, |ui| {
                    let response = egui::Window::new("Table")
                        .default_pos([20.0, 20.0])
                        .default_size([500.0, 150.0])
                        .min_width(100.0)
                        .show(ui, |ui| {
                            content_width = ui.available_width();
                            // The cell margin is added around the column width:
                            let margin_x = ui.visuals().table.cell_margin.sum().x;
                            TableBuilder::new(ui)
                                .cell_layout(Layout::left_to_right(Align::Center))
                                .column(if remainder {
                                    Column::remainder().clip(clip)
                                } else {
                                    Column::exact(content_width - margin_x).clip(clip)
                                })
                                .auto_shrink([false, false])
                                .body(|mut body| {
                                    body.row(20.0, |mut row| {
                                        row.col(|ui| {
                                            let label = egui::Label::new(
                                                "A long table label that should not prevent the window from shrinking",
                                            );
                                            ui.add(if truncate { label.truncate() } else { label });
                                        });
                                    });
                                });
                        });
                    if let Some(response) = response {
                        window_rect = response.response.rect;
                    }
                });
                output.drop_without_applying_deltas();
                (window_rect, content_width)
            };

            for _ in 0..5 {
                frame(vec![]);
            }
            let (rect, initial_width) = frame(vec![]);
            assert!(initial_width > 400.0);
            let start = egui::pos2(rect.right(), rect.center().y);
            frame(vec![egui::Event::PointerMoved(start)]);
            frame(vec![egui::Event::PointerButton {
                pos: start,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: egui::Modifiers::NONE,
            }]);
            let end = start - vec2(350.0, 0.0);
            for _ in 0..5 {
                frame(vec![egui::Event::PointerMoved(end)]);
            }
            frame(vec![egui::Event::PointerButton {
                pos: end,
                button: egui::PointerButton::Primary,
                pressed: false,
                modifiers: egui::Modifiers::NONE,
            }]);
            let (_, final_width) = frame(vec![]);
            if clip || truncate {
                assert!(
                    final_width < 200.0,
                    "clip={clip}, truncate={truncate}, remainder={remainder}: {initial_width} -> {final_width}"
                );
            } else {
                assert!(
                    final_width > 300.0,
                    "Unclipped content lost its minimum: {final_width}"
                );
            }
        }
    }
}

#[test]
fn automatic_columns_measure_clipped_content() {
    for clip in [false, true] {
        let ctx = Context::default();
        let mut width = 0.0;
        for _ in 0..5 {
            ctx.run_ui(Default::default(), |ui| {
                TableBuilder::new(ui)
                    .column(Column::auto().clip(clip))
                    .vscroll(false)
                    .body(|mut body| {
                        body.row(20.0, |mut row| {
                            row.col(|ui| {
                                width = ui.available_width();
                                ui.allocate_space(vec2(400.0, 20.0));
                            });
                        });
                    });
            })
            .drop_without_applying_deltas();
        }
        assert_eq!(width, 400.0);
    }
}

#[test]
fn strip_sizing_respects_clipping_in_both_directions() {
    for clip in [false, true] {
        for horizontal in [false, true] {
            let ctx = Context::default();
            let mut measured = egui::Vec2::ZERO;
            ctx.run_ui(Default::default(), |ui| {
                let mut ui = ui.new_child(UiBuilder::new().sizing_pass().max_rect(
                    egui::Rect::from_min_size(ui.cursor().min, vec2(100.0, 80.0)),
                ));
                let builder = egui_extras::StripBuilder::new(&mut ui)
                    .clip(clip)
                    .size(egui_extras::Size::exact(40.0));
                let contents = |mut strip: egui_extras::Strip<'_, '_>| {
                    strip.cell(|ui| {
                        ui.allocate_space(vec2(400.0, 300.0));
                    });
                };
                if horizontal {
                    builder.horizontal(contents);
                } else {
                    builder.vertical(contents);
                }
                measured = ui.min_size();
            })
            .drop_without_applying_deltas();
            let expected = if !clip {
                vec2(400.0, 300.0)
            } else if horizontal {
                vec2(40.0, 80.0)
            } else {
                vec2(100.0, 40.0)
            };
            assert_eq!(measured, expected);
        }
    }
}

#[test]
fn column_resize_cursor_persists_on_press_before_drag() {
    let ctx = Context::default();

    let frame = |events| {
        let mut col0_rect = egui::Rect::NOTHING;
        let mut col1_rect = egui::Rect::NOTHING;
        let input = egui::RawInput {
            screen_rect: Some(egui::Rect::from_min_size(
                egui::Pos2::ZERO,
                vec2(400.0, 200.0),
            )),
            events,
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            TableBuilder::new(ui)
                .resizable(true)
                .column(Column::initial(100.0))
                .column(Column::remainder())
                .vscroll(false)
                .body(|mut body| {
                    body.row(20.0, |mut row| {
                        row.col(|ui| {
                            col0_rect = ui.max_rect();
                            ui.label("Col 0");
                        });
                        row.col(|ui| {
                            col1_rect = ui.max_rect();
                            ui.label("Col 1");
                        });
                    });
                });
        });
        let cursor = output.platform_output.cursor_icon;
        output.drop_without_applying_deltas();
        (cursor, col0_rect, col1_rect)
    };

    // Stabilize layout
    frame(vec![]);
    let (_, col0_rect, col1_rect) = frame(vec![]);

    let divider_pos = egui::pos2(
        0.5 * (col0_rect.right() + col1_rect.left()),
        col0_rect.center().y,
    );

    // 1. Hovering the divider shows ResizeColumn
    let (cursor, _, _) = frame(vec![egui::Event::PointerMoved(divider_pos)]);
    assert_eq!(cursor, egui::CursorIcon::ResizeColumn);

    // 2. Pressing without dragging past the threshold must keep ResizeColumn
    let (cursor, _, _) = frame(vec![egui::Event::PointerButton {
        pos: divider_pos,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    assert_eq!(cursor, egui::CursorIcon::ResizeColumn);

    // 3. Holding pointer down without moving still keeps ResizeColumn
    let (cursor, _, _) = frame(vec![]);
    assert_eq!(cursor, egui::CursorIcon::ResizeColumn);

    // Release
    frame(vec![egui::Event::PointerButton {
        pos: divider_pos,
        button: egui::PointerButton::Primary,
        pressed: false,
        modifiers: egui::Modifiers::NONE,
    }]);

    // 4. Pressing elsewhere and dragging over the divider must NOT show ResizeColumn
    let elsewhere = egui::pos2(col0_rect.left() + 5.0, col0_rect.center().y);
    frame(vec![egui::Event::PointerMoved(elsewhere)]);
    frame(vec![egui::Event::PointerButton {
        pos: elsewhere,
        button: egui::PointerButton::Primary,
        pressed: true,
        modifiers: egui::Modifiers::NONE,
    }]);
    let (cursor, _, _) = frame(vec![egui::Event::PointerMoved(divider_pos)]);
    assert_ne!(cursor, egui::CursorIcon::ResizeColumn);
}

#[test]
fn double_clicking_column_separator_auto_sizes_column() {
    for header in [false, true] {
        for clip in [false, true] {
            for content_width in [60.0, 300.0] {
                let ctx = Context::default();
                let mut cell_rect = egui::Rect::NOTHING;
                let mut frame = |events| {
                    let input = egui::RawInput {
                        events,
                        ..Default::default()
                    };
                    ctx.run_ui(input, |ui| {
                        let builder = TableBuilder::new(ui)
                            .column(Column::initial(150.0).clip(clip).resizable(true))
                            .column(Column::remainder())
                            .vscroll(false);
                        let add_body = |mut body: egui_extras::TableBody<'_>| {
                            body.row(20.0, |mut row| {
                                row.col(|ui| {
                                    cell_rect = ui.max_rect();
                                    ui.allocate_space(vec2(content_width, 20.0));
                                });
                                row.col(|_| {});
                            });
                        };
                        if header {
                            builder
                                .header(20.0, |mut header| {
                                    header.col(|_| {});
                                    header.col(|_| {});
                                })
                                .body(add_body);
                        } else {
                            builder.body(add_body);
                        }
                    })
                    .drop_without_applying_deltas();
                    cell_rect
                };
                let button = |pos, pressed| egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed,
                    modifiers: egui::Modifiers::NONE,
                };

                for _ in 0..3 {
                    frame(vec![]);
                }
                let cell_rect = frame(vec![]);
                let spacing_x = ctx.global_style().spacing.item_spacing.x;
                let separator =
                    egui::pos2(cell_rect.right() + 0.5 * spacing_x, cell_rect.center().y);
                frame(vec![egui::Event::PointerMoved(separator)]);
                for pressed in [true, false, true, false] {
                    frame(vec![button(separator, pressed)]);
                }
                assert_eq!(
                    frame(vec![]).width(),
                    content_width,
                    "header={header}, clip={clip}, content_width={content_width}"
                );
            }
        }
    }
}
