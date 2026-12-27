//! Right-to-left UI layout and bidirectional text.
//!
//! The Arabic shaping tests need the `default_fonts` feature, like `eframe` and CI
//! (`cargo test --all-features`). Run them with `--features default_fonts`.

use egui::{CentralPanel, Context, Rect};

#[test]
fn right_to_left_flips_horizontal_layout() {
    let ctx = Context::default();
    assert!(!ctx.right_to_left());
    ctx.set_right_to_left(true);
    assert!(ctx.right_to_left());

    let mut first = Rect::NOTHING;
    let mut second = Rect::NOTHING;
    let mut third = Rect::NOTHING;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        assert!(
            ui.layout().prefer_right_to_left(),
            "the root ui follows the right-to-left style"
        );
        CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                first = ui.button("الأول").rect;
                second = ui.button("الثاني").rect;
                third = ui.button("الثالث").rect;
            });
        });
    });
    output.textures_delta.clear();

    assert!(first.left() > second.left(), "first button is on the right");
    assert!(
        second.left() > third.left(),
        "second button is right of the third"
    );
    assert!(first.max.x > third.max.x);
    assert_eq!(first.top(), second.top(), "all on the same row");
}

#[test]
fn left_to_right_is_the_default_and_can_be_restored() {
    let ctx = Context::default();
    let mut first = Rect::NOTHING;
    let mut second = Rect::NOTHING;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                first = ui.button("First").rect;
                second = ui.button("Second").rect;
            });
        });
    });
    output.textures_delta.clear();
    assert!(first.left() < second.left(), "default is left-to-right");

    ctx.set_right_to_left(true);
    ctx.set_right_to_left(false);
    assert!(!ctx.right_to_left());

    let mut first = Rect::NOTHING;
    let mut second = Rect::NOTHING;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        CentralPanel::default().show(ui, |ui| {
            ui.horizontal(|ui| {
                first = ui.button("First").rect;
                second = ui.button("Second").rect;
            });
        });
    });
    output.textures_delta.clear();
    assert!(first.left() < second.left(), "restored to left-to-right");
}

#[test]
fn arabic_text_is_shaped_in_egui_labels() {
    // The bundled Arabic font is part of the default fonts, so Arabic text
    // has real glyphs (not the replacement box) without any setup.
    let ctx = Context::default();
    assert!(
        ctx.fonts_mut(|fonts| fonts.has_glyphs(&egui::FontId::proportional(14.0), "مرحبا بالعالم")),
        "the default fonts have Arabic glyphs"
    );
    let mut galley = None;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        CentralPanel::default().show(ui, |ui| {
            let response = ui.label("مرحبا بالعالم");
            galley = Some(response);
        });
    });
    output.textures_delta.clear();

    let response = galley.expect("label response");
    assert!(
        response.rect.width() > 20.0,
        "Arabic label has a real width"
    );
    assert!(
        response.rect.height() > 5.0,
        "Arabic label has a real height"
    );
}

#[test]
fn text_edit_types_arabic_and_moves_the_caret_visually() {
    let ctx = Context::default();
    let id = egui::Id::unique("arabic_text_edit");
    let mut text = String::new();

    let run = |text: &mut String, events: Vec<egui::Event>| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events,
                focused: true,
                ..Default::default()
            },
            |ui| {
                CentralPanel::default().show(ui, |ui| {
                    let response = ui.add(egui::TextEdit::singleline(text).id(id));
                    if !response.has_focus() {
                        response.request_focus();
                    }
                });
            },
        );
        output.textures_delta.clear();
    };

    // Frame 1: focus the text edit.
    run(&mut text, vec![]);
    // Frame 2: type Arabic text.
    run(&mut text, vec![egui::Event::Text("مرحبا".to_owned())]);
    assert_eq!(text, "مرحبا");
    let state = egui::TextEdit::load_state(&ctx, id).unwrap();
    assert_eq!(
        state.cursor.char_range().unwrap().primary.index.0,
        5,
        "caret is at the logical end"
    );

    // In right-to-left text the logical end is on the left.
    // Moving visually right goes to the previous logical character:
    run(
        &mut text,
        vec![egui::Event::Key {
            key: egui::Key::ArrowRight,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: Default::default(),
        }],
    );
    let state = egui::TextEdit::load_state(&ctx, id).unwrap();
    assert_eq!(
        state.cursor.char_range().unwrap().primary.index.0,
        4,
        "ArrowRight moves the caret visually right, into the right-to-left text"
    );

    // Typing now inserts before the last letter:
    run(&mut text, vec![egui::Event::Text("X".to_owned())]);
    assert_eq!(text, "مرحبXا");
}

#[test]
fn grid_starts_from_the_right_in_right_to_left() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);
    let mut cells: Vec<(Rect, Rect)> = Vec::new();
    for _ in 0..3 {
        cells.clear();
        let mut output = ctx.run_ui(Default::default(), |ui| {
            CentralPanel::default().show(ui, |ui| {
                egui::Grid::new("rtl_grid").num_columns(2).show(ui, |ui| {
                    let a = ui.label("الأول");
                    let b = ui.label("الثاني");
                    cells.push((a.rect, b.rect));
                    ui.end_row();
                    let c = ui.label("الثالث");
                    let d = ui.label("الرابع");
                    cells.push((c.rect, d.rect));
                    ui.end_row();
                });
            });
        });
        output.textures_delta.clear();
    }
    assert_eq!(cells.len(), 2);
    let (a, b) = cells[0];
    let (c, d) = cells[1];
    assert!(
        a.left() > b.left(),
        "first column is right of the second: {a:?} vs {b:?}"
    );
    assert!(c.left() > d.left());
    assert!((a.top() - b.top()).abs() < 1.0, "cells share a row");
    assert!(
        (a.right() - c.right()).abs() < 1.0,
        "first column right edges line up across rows: {a:?} vs {c:?}"
    );
    assert!(
        (b.right() - d.right()).abs() < 1.0,
        "second column right edges line up across rows: {b:?} vs {d:?}"
    );
    assert!((a.top() - c.top()).abs() > 1.0, "rows stack top-down");
}

#[test]
fn slider_runs_right_to_left() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);
    let mut value = 50.0_f32;

    let frame = |events: Vec<egui::Event>, value: &mut f32| -> Rect {
        let mut slider_rect = Rect::NOTHING;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                CentralPanel::default().show(ui, |ui| {
                    slider_rect = ui
                        .add(egui::Slider::new(value, 0.0..=100.0).show_value(false))
                        .rect;
                });
            },
        );
        output.textures_delta.clear();
        slider_rect
    };

    let rect = frame(vec![], &mut value);

    // Pressing near the right end must give a value near the minimum:
    let right = egui::pos2(rect.right() - 2.0, rect.center().y);
    frame(
        vec![
            egui::Event::PointerMoved(right),
            egui::Event::PointerButton {
                pos: right,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        &mut value,
    );
    assert!(
        value < 5.0,
        "right end of a right-to-left slider is the minimum, got {value}"
    );

    // Release, then press near the left end: the maximum.
    let left = egui::pos2(rect.left() + 2.0, rect.center().y);
    frame(
        vec![egui::Event::PointerButton {
            pos: right,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
        &mut value,
    );
    frame(
        vec![
            egui::Event::PointerMoved(left),
            egui::Event::PointerButton {
                pos: left,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        &mut value,
    );
    assert!(
        value > 95.0,
        "left end of a right-to-left slider is the maximum, got {value}"
    );
}

#[test]
fn progress_bar_fills_from_the_right_in_right_to_left() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);
    let mut rect = Rect::NOTHING;
    let mut output = ctx.run_ui(Default::default(), |ui| {
        CentralPanel::default().show(ui, |ui| {
            rect = ui
                .add(egui::ProgressBar::new(0.25).desired_width(200.0))
                .rect;
        });
    });

    let fill_color = ctx.global_style().visuals.selection.bg_fill;
    let mut filled = None;
    for clipped in &output.shapes {
        if let egui::epaint::Shape::Rect(rect_shape) = &clipped.shape
            && rect_shape.fill == fill_color
        {
            filled = Some(rect_shape.rect);
        }
    }
    output.textures_delta.clear();

    let filled = filled.expect("the progress fill is painted");
    assert!(
        (filled.max.x - rect.max.x).abs() < 0.5,
        "fill grows from the right edge: {filled:?} in {rect:?}"
    );
    assert!(
        (filled.width() - rect.width() * 0.25).abs() < 1.0,
        "fill width matches the progress: {filled:?} in {rect:?}"
    );
}

#[test]
fn combo_box_popup_grows_leftwards_in_right_to_left() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);
    let mut button_rect = Rect::NOTHING;
    let mut item_rect = None;

    for frame in 0..4 {
        let events = if frame == 1 {
            let pos = button_rect.center();
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ]
        } else {
            vec![]
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                CentralPanel::default().show(ui, |ui| {
                    let response = egui::ComboBox::from_id_salt("rtl_combo")
                        .width(80.0)
                        .selected_text("اختر")
                        .show_ui(ui, |ui| {
                            let item = ui.selectable_label(false, "خيار طويل جدا يتجاوز عرض الزر");
                            item_rect = Some(item.rect);
                        });
                    button_rect = response.response.rect;
                });
            },
        );
        output.textures_delta.clear();
    }

    let item = item_rect.expect("the combo popup is open after a click");
    assert!(
        item.right() <= button_rect.right() + 1.0,
        "the popup stays left of the right edge of the button: {item:?} vs {button_rect:?}"
    );
    assert!(
        item.left() < button_rect.left() - 10.0,
        "a long popup grows leftwards: {item:?} vs {button_rect:?}"
    );
}

#[test]
fn vertical_scroll_bar_sits_on_the_left_in_right_to_left() {
    use egui::containers::scroll_area::ScrollBarVisibility;

    let run = |right_to_left: bool| -> (Rect, Rect, Rect, Rect) {
        let ctx = Context::default();
        ctx.set_right_to_left(right_to_left);
        let mut outer_rect = Rect::NOTHING;
        let mut inner_rect = Rect::NOTHING;
        let mut content_clip = Rect::NOTHING;
        let mut area_clip = Rect::NOTHING;
        for frame in 0..6 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(frame as f64 * 0.2),
                    ..Default::default()
                },
                |ui| {
                    CentralPanel::default().show(ui, |ui| {
                        // Solid bars take up space, so the content rect shows which side they use:
                        ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
                        area_clip = ui.clip_rect();
                        outer_rect = ui.available_rect_before_wrap();
                        let out = egui::ScrollArea::vertical()
                            .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible)
                            .show(ui, |ui| {
                                content_clip = ui.clip_rect();
                                for i in 0..40 {
                                    ui.label(format!("سطر رقم {i}"));
                                }
                            });
                        inner_rect = out.inner_rect;
                    });
                },
            );
            output.textures_delta.clear();
        }
        (outer_rect, inner_rect, area_clip, content_clip)
    };

    let (outer_rtl, inner_rtl, area_clip_rtl, content_clip_rtl) = run(true);
    assert!(
        inner_rtl.min.x > outer_rtl.min.x + 2.0,
        "right-to-left leaves room for the bar on the left: {inner_rtl:?} in {outer_rtl:?}"
    );
    assert!(
        (inner_rtl.max.x - outer_rtl.max.x).abs() < 2.0,
        "right-to-left content reaches the right edge: {inner_rtl:?} in {outer_rtl:?}"
    );
    let bar_use_rtl = inner_rtl.min.x - outer_rtl.min.x;
    assert!(
        (content_clip_rtl.min.x - (area_clip_rtl.min.x + bar_use_rtl)).abs() < 2.0,
        "the content clip starts after the left bar: {content_clip_rtl:?} vs {area_clip_rtl:?} (bar {bar_use_rtl})"
    );
    assert!(
        (content_clip_rtl.max.x - area_clip_rtl.max.x).abs() < 2.0,
        "the content clip keeps the right edge of the content: {content_clip_rtl:?} vs {area_clip_rtl:?}"
    );

    let (outer_ltr, inner_ltr, area_clip_ltr, content_clip_ltr) = run(false);
    assert!(
        (inner_ltr.min.x - outer_ltr.min.x).abs() < 2.0,
        "left-to-right content starts at the left edge: {inner_ltr:?} in {outer_ltr:?}"
    );
    assert!(
        inner_ltr.max.x < outer_ltr.max.x - 2.0,
        "left-to-right leaves room for the bar on the right: {inner_ltr:?} in {outer_ltr:?}"
    );
    let bar_use_ltr = outer_ltr.max.x - inner_ltr.max.x;
    assert!(
        (content_clip_ltr.min.x - area_clip_ltr.min.x).abs() < 2.0,
        "the content clip keeps the left edge of the content: {content_clip_ltr:?} vs {area_clip_ltr:?}"
    );
    assert!(
        (content_clip_ltr.max.x - (area_clip_ltr.max.x - bar_use_ltr)).abs() < 2.0,
        "the content clip ends before the right bar: {content_clip_ltr:?} vs {area_clip_ltr:?} (bar {bar_use_ltr})"
    );
}

#[test]
fn range_slider_runs_right_to_left() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);
    let mut low = 20.0_f32;
    let mut high = 80.0_f32;

    let frame = |events: Vec<egui::Event>, low: &mut f32, high: &mut f32| -> Rect {
        let mut slider_rect = Rect::NOTHING;
        let mut output = ctx.run_ui(
            egui::RawInput {
                events,
                ..Default::default()
            },
            |ui| {
                CentralPanel::default().show(ui, |ui| {
                    slider_rect = ui
                        .add(egui::RangeSlider::new(low, high, 0.0..=100.0).show_value(false))
                        .rect;
                });
            },
        );
        output.textures_delta.clear();
        slider_rect
    };

    let rect = frame(vec![], &mut low, &mut high);

    // Pressing near the right end grabs the lower handle and takes it to the minimum:
    let right = egui::pos2(rect.right() - 2.0, rect.center().y);
    frame(
        vec![
            egui::Event::PointerMoved(right),
            egui::Event::PointerButton {
                pos: right,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        &mut low,
        &mut high,
    );
    assert!(
        low < 5.0,
        "the right end of a right-to-left range slider is the minimum, low = {low}"
    );
    assert!(
        (high - 80.0).abs() < 0.5,
        "the upper handle stays put, high = {high}"
    );

    // Release, then press near the left end: the upper handle goes to the maximum.
    frame(
        vec![egui::Event::PointerButton {
            pos: right,
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
        &mut low,
        &mut high,
    );
    let left = egui::pos2(rect.left() + 2.0, rect.center().y);
    frame(
        vec![
            egui::Event::PointerMoved(left),
            egui::Event::PointerButton {
                pos: left,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
        &mut low,
        &mut high,
    );
    assert!(
        high > 95.0,
        "the left end of a right-to-left range slider is the maximum, high = {high}"
    );
}

#[test]
fn text_edit_accepts_arabic_ime_preedit_and_commit() {
    use egui::ImeEvent;

    let ctx = Context::default();
    let id = egui::Id::unique("arabic_ime_edit");
    let mut text = String::new();

    let run = |text: &mut String, events: Vec<egui::Event>| {
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(400.0, 300.0),
                )),
                events,
                focused: true,
                ..Default::default()
            },
            |ui| {
                CentralPanel::default().show(ui, |ui| {
                    let response = ui.add(egui::TextEdit::singleline(text).id(id));
                    if !response.has_focus() {
                        response.request_focus();
                    }
                });
            },
        );
        output.textures_delta.clear();
    };

    // Frame 1: focus the text edit.
    run(&mut text, vec![]);
    // Frame 2: the IME starts composing Arabic text.
    run(
        &mut text,
        vec![egui::Event::Ime(ImeEvent::Preedit {
            text: "مرح".to_owned(),
            active_range_chars: Some(0..3),
        })],
    );
    assert_eq!(text, "مرح", "the pre-edit text is shown in the field");
    let state = egui::TextEdit::load_state(&ctx, id).unwrap();
    assert_eq!(state.cursor.char_range().unwrap().primary.index.0, 3);

    // Frame 3: the IME commits the final word and replaces the pre-edit text.
    run(
        &mut text,
        vec![egui::Event::Ime(ImeEvent::Commit("مرحبا".to_owned()))],
    );
    assert_eq!(text, "مرحبا");
    let state = egui::TextEdit::load_state(&ctx, id).unwrap();
    assert_eq!(state.cursor.char_range().unwrap().primary.index.0, 5);
}

#[test]
fn window_title_bar_drags_in_right_to_left() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);
    let mut open = true;

    let run = |events: Vec<egui::Event>, open: &mut bool| -> Rect {
        let mut window_rect = Rect::NOTHING;
        let mut output = ctx.run_ui(
            egui::RawInput {
                screen_rect: Some(Rect::from_min_size(
                    egui::Pos2::ZERO,
                    egui::vec2(800.0, 600.0),
                )),
                events,
                ..Default::default()
            },
            |ui| {
                let response = egui::Window::new("نافذة")
                    .open(open)
                    .collapsible(true)
                    .drag_area(egui::WindowDrag::TitleBar)
                    .default_pos([100.0, 100.0])
                    .default_size([300.0, 200.0])
                    .show(ui.ctx(), |ui| {
                        ui.label("محتوى");
                    });
                window_rect = response.expect("window is shown").response.rect;
            },
        );
        output.textures_delta.clear();
        window_rect
    };

    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };

    let rect = run(vec![], &mut open);
    let from = egui::pos2(rect.center().x, rect.top() + 10.0);
    let to = from + egui::vec2(40.0, 30.0);
    run(vec![egui::Event::PointerMoved(from)], &mut open);
    run(vec![button(from, true)], &mut open);
    run(
        vec![egui::Event::PointerMoved(from.lerp(to, 0.5))],
        &mut open,
    );
    run(vec![egui::Event::PointerMoved(to)], &mut open);
    run(vec![button(to, false)], &mut open);
    let moved = run(vec![], &mut open);

    assert!(
        moved.min.x > rect.min.x + 20.0 && moved.min.y > rect.min.y + 15.0,
        "dragging the title bar moves the window to the right: {rect:?} -> {moved:?}"
    );
    assert!(open, "the window stays open");
}

#[test]
fn horizontal_scroll_area_runs_right_to_left() {
    use egui::containers::scroll_area::ScrollBarVisibility;

    #[derive(Clone, Copy)]
    struct Snapshot {
        inner_rect: Rect,
        first_button: Rect,
        offset: egui::Vec2,
        content_size: egui::Vec2,
    }

    fn run(
        ctx: &Context,
        events: Vec<egui::Event>,
        scroll_offset: Option<f32>,
        time: f64,
    ) -> Snapshot {
        let mut inner_rect = Rect::NOTHING;
        let mut first_button = Rect::NOTHING;
        let mut offset = egui::Vec2::ZERO;
        let mut content_size = egui::Vec2::ZERO;
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(time),
                events,
                ..Default::default()
            },
            |ui| {
                CentralPanel::default().show(ui, |ui| {
                    ui.style_mut().spacing.scroll = egui::style::ScrollStyle::solid();
                    let mut area = egui::ScrollArea::horizontal()
                        .auto_shrink(egui::Vec2b::FALSE)
                        .scroll_bar_visibility(ScrollBarVisibility::AlwaysVisible);
                    if let Some(scroll_offset) = scroll_offset {
                        area = area.horizontal_scroll_offset(scroll_offset);
                    }
                    let out = area.show(ui, |ui| {
                        ui.horizontal(|ui| {
                            for i in 0..300 {
                                let response = ui.button(format!("زر {i}"));
                                if i == 0 {
                                    first_button = response.rect;
                                }
                            }
                        });
                    });
                    inner_rect = out.inner_rect;
                    offset = out.state.unclamped_offset();
                    content_size = out.content_size;
                });
            },
        );
        output.textures_delta.clear();
        Snapshot {
            inner_rect,
            first_button,
            offset,
            content_size,
        }
    }

    let button = |pos, pressed| egui::Event::PointerButton {
        pos,
        button: egui::PointerButton::Primary,
        pressed,
        modifiers: Default::default(),
    };

    let ctx = Context::default();
    ctx.set_right_to_left(true);

    // Let the solid bar grow to its full width:
    let mut snap = run(&ctx, vec![], None, 0.0);
    for step in 1..6 {
        snap = run(&ctx, vec![], None, step as f64 * 0.2);
    }

    let start_x = snap.first_button.min.x;
    assert!(
        snap.offset.x.abs() < 0.5,
        "a right-to-left horizontal area starts at offset zero: {:?}",
        snap.offset
    );
    assert!(
        snap.first_button.max.x > snap.inner_rect.max.x - 20.0,
        "the first item sits at the right edge: {:?} in {:?}",
        snap.first_button,
        snap.inner_rect
    );
    assert!(
        snap.content_size.x > snap.inner_rect.width() + 100.0,
        "the content should be wider than the area: {:?} in {:?}",
        snap.content_size,
        snap.inner_rect
    );

    // Scrolling forward shifts the content to the right (toward the logical end on the left):
    snap = run(&ctx, vec![], Some(100.0), 1.4);
    assert!(
        snap.offset.x > 99.0,
        "the offset follows the explicit scroll offset: {:?}",
        snap.offset
    );
    assert!(
        (snap.first_button.min.x - start_x - 100.0).abs() < 2.0,
        "content moves right when scrolled: {} -> {}",
        start_x,
        snap.first_button.min.x
    );

    // Reset to the start, then click near the left end of the scroll bar:
    // in a right-to-left area that is the far end of the content.
    snap = run(&ctx, vec![], Some(0.0), 1.6);
    let max_offset = snap.content_size.x - snap.inner_rect.width();
    let bar_y = snap.inner_rect.max.y + 5.0;
    let near_left = egui::pos2(snap.inner_rect.min.x + 8.0, bar_y);
    snap = run(
        &ctx,
        vec![
            egui::Event::PointerMoved(near_left),
            button(near_left, true),
        ],
        None,
        2.0,
    );
    assert!(
        (snap.offset.x - max_offset).abs() < 1.0,
        "clicking the left end of a right-to-left bar scrolls to the end: {} vs {max_offset}",
        snap.offset.x
    );
    let _ = run(&ctx, vec![button(near_left, false)], None, 2.2);

    // Reset to the start, grab the handle near the right end, and drag it left:
    snap = run(&ctx, vec![], Some(0.0), 2.4);
    assert!(
        snap.offset.x.abs() < 0.5,
        "reset to the start: {:?}",
        snap.offset
    );
    let handle_point = egui::pos2(snap.inner_rect.max.x - 20.0, bar_y);
    let drag_to = handle_point - egui::vec2(120.0, 0.0);
    let _ = run(
        &ctx,
        vec![
            egui::Event::PointerMoved(handle_point),
            button(handle_point, true),
        ],
        None,
        2.8,
    );
    let _ = run(&ctx, vec![egui::Event::PointerMoved(drag_to)], None, 3.0);
    // The content is laid out before the drag is applied, so give it one frame:
    snap = run(&ctx, vec![], None, 3.1);
    let dragged = snap.offset.x;
    assert!(
        dragged > 20.0 && dragged < max_offset,
        "dragging the handle left scrolls partway: {dragged} (max {max_offset})"
    );
    assert!(
        (snap.first_button.min.x - start_x - dragged).abs() < 2.0,
        "the content follows the dragged handle: {} -> {} vs {dragged}",
        start_x,
        snap.first_button.min.x
    );
    snap = run(
        &ctx,
        vec![egui::Event::PointerMoved(drag_to), button(drag_to, false)],
        None,
        3.2,
    );
    assert!(
        snap.offset.x > 0.0,
        "the drag stays scrolled: {:?}",
        snap.offset
    );
}

#[test]
fn scroll_to_rect_and_stick_work_in_right_to_left_horizontal_area() {
    use egui::containers::scroll_area::ScrollBarVisibility;

    #[derive(Clone, Copy)]
    struct Snapshot {
        inner_rect: Rect,
        mid_button: Rect,
        offset: egui::Vec2,
    }

    fn run(
        ctx: &Context,
        scroll_offset: Option<f32>,
        scroll_to: Option<Rect>,
        stick_to_right: bool,
    ) -> Snapshot {
        let mut inner_rect = Rect::NOTHING;
        let mut mid_button = Rect::NOTHING;
        let mut offset = egui::Vec2::ZERO;
        let mut output = ctx.run_ui(egui::RawInput::default(), |ui| {
            CentralPanel::default().show(ui, |ui| {
                let mut area = egui::ScrollArea::horizontal()
                    .auto_shrink(egui::Vec2b::FALSE)
                    .scroll_bar_visibility(ScrollBarVisibility::AlwaysHidden)
                    .stick_to_right(stick_to_right);
                if let Some(scroll_offset) = scroll_offset {
                    area = area.horizontal_scroll_offset(scroll_offset);
                }
                let out = area.show(ui, |ui| {
                    ui.horizontal(|ui| {
                        for i in 0..300 {
                            let response = ui.button(format!("زر {i}"));
                            if i == 150 {
                                mid_button = response.rect;
                            }
                        }
                    });
                    if let Some(rect) = scroll_to {
                        ui.scroll_to_rect_animation(
                            rect,
                            Some(egui::Align::Center),
                            egui::style::ScrollAnimation::none(),
                        );
                    }
                });
                inner_rect = out.inner_rect;
                offset = out.state.unclamped_offset();
            });
        });
        output.textures_delta.clear();
        Snapshot {
            inner_rect,
            mid_button,
            offset,
        }
    }

    let ctx = Context::default();
    ctx.set_right_to_left(true);

    let _ = run(&ctx, None, None, false);
    let snap = run(&ctx, None, None, false);
    let target = snap.mid_button;
    let clip_center = snap.inner_rect.center().x;

    // Scroll the middle button to the centre of the area:
    let _ = run(&ctx, None, Some(target), false);
    // The offset is applied after this frame's layout, so let it settle:
    let _ = run(&ctx, None, None, false);
    let snap = run(&ctx, None, None, false);
    assert!(
        (snap.mid_button.center().x - clip_center).abs() < 2.0,
        "the target should be centred: {} vs {clip_center} (offset {:?})",
        snap.mid_button.center().x,
        snap.offset
    );

    // stick_to_right keeps a right-to-left area at its right edge (offset zero):
    let stick_ctx = Context::default();
    stick_ctx.set_right_to_left(true);
    let snap = run(&stick_ctx, Some(100.0), None, true);
    assert!(
        snap.offset.x.abs() < 0.5,
        "stick_to_right holds offset zero in a right-to-left area: {:?}",
        snap.offset
    );
}

#[derive(Clone, Copy)]
struct ResizeSnap {
    rect: Rect,
    corner_size: f32,
}

fn run_resize(ctx: &Context, time: f64, events: Vec<egui::Event>) -> ResizeSnap {
    let mut rect = Rect::NOTHING;
    let mut corner_size = 0.0;
    let mut output = ctx.run_ui(
        egui::RawInput {
            screen_rect: Some(Rect::from_min_size(
                egui::Pos2::ZERO,
                egui::vec2(400.0, 300.0),
            )),
            time: Some(time),
            events,
            ..Default::default()
        },
        |ui| {
            CentralPanel::default().show(ui, |ui| {
                corner_size = ui.visuals().resize_corner_size;
                egui::Resize::default()
                    .default_size(egui::vec2(200.0, 100.0))
                    .min_size(egui::vec2(100.0, 50.0))
                    .show(ui, |ui| {
                        rect = ui.max_rect();
                        ui.label("محتوى");
                    });
            });
        },
    );
    output.textures_delta.clear();
    ResizeSnap { rect, corner_size }
}

#[test]
fn resize_area_runs_right_to_left() {
    let ctx = Context::default();
    ctx.set_right_to_left(true);

    let _ = run_resize(&ctx, 0.0, vec![]);
    let snap = run_resize(&ctx, 0.1, vec![]);
    // The region is anchored at the right side of the panel:
    assert!(
        (snap.rect.right() - 392.0).abs() < 0.6,
        "region right edge: {:?}",
        snap.rect
    );
    assert!(
        (snap.rect.width() - 200.0).abs() < 0.6,
        "region width: {:?}",
        snap.rect
    );

    // Grab the bottom-left corner:
    let corner_center = egui::pos2(
        snap.rect.left() + 0.5 * snap.corner_size,
        snap.rect.bottom() - 0.5 * snap.corner_size,
    );
    let _ = run_resize(
        &ctx,
        0.2,
        vec![
            egui::Event::PointerMoved(corner_center),
            egui::Event::PointerButton {
                pos: corner_center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    // Drag it 30 points to the left: the region grows to the left, keeping its right edge:
    let _ = run_resize(
        &ctx,
        0.3,
        vec![egui::Event::PointerMoved(egui::pos2(
            corner_center.x - 15.0,
            corner_center.y,
        ))],
    );
    let _ = run_resize(
        &ctx,
        0.4,
        vec![egui::Event::PointerMoved(egui::pos2(
            corner_center.x - 30.0,
            corner_center.y,
        ))],
    );
    let _ = run_resize(
        &ctx,
        0.5,
        vec![egui::Event::PointerButton {
            pos: egui::pos2(corner_center.x - 30.0, corner_center.y),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    let _ = run_resize(&ctx, 0.6, vec![]);
    let snap2 = run_resize(&ctx, 0.7, vec![]);

    assert!(
        (snap2.rect.width() - 230.0).abs() < 0.6,
        "width should grow by 30: {:?}",
        snap2.rect
    );
    assert!(
        (snap2.rect.right() - 392.0).abs() < 0.6,
        "right edge stays anchored: {:?}",
        snap2.rect
    );
    assert!(
        (snap2.rect.left() - (snap.rect.left() - 30.0)).abs() < 0.6,
        "left edge moves left: {:?} -> {:?}",
        snap.rect,
        snap2.rect
    );

    // Grab the corner again and drag it far to the right: the region shrinks and stops at the minimum width:
    let corner_center = egui::pos2(
        snap2.rect.left() + 0.5 * snap2.corner_size,
        snap2.rect.bottom() - 0.5 * snap2.corner_size,
    );
    let _ = run_resize(
        &ctx,
        0.8,
        vec![
            egui::Event::PointerMoved(corner_center),
            egui::Event::PointerButton {
                pos: corner_center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    let _ = run_resize(
        &ctx,
        0.9,
        vec![egui::Event::PointerMoved(egui::pos2(
            corner_center.x + 100.0,
            corner_center.y,
        ))],
    );
    let _ = run_resize(
        &ctx,
        1.0,
        vec![egui::Event::PointerMoved(egui::pos2(
            corner_center.x + 200.0,
            corner_center.y,
        ))],
    );
    let _ = run_resize(
        &ctx,
        1.1,
        vec![egui::Event::PointerButton {
            pos: egui::pos2(corner_center.x + 200.0, corner_center.y),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    let _ = run_resize(&ctx, 1.2, vec![]);
    let snap3 = run_resize(&ctx, 1.3, vec![]);
    assert!(
        (snap3.rect.width() - 100.0).abs() < 0.6,
        "shrinking should stop at the minimum width: {:?}",
        snap3.rect
    );
    assert!(
        (snap3.rect.right() - 392.0).abs() < 0.6,
        "right edge stays anchored while shrinking: {:?}",
        snap3.rect
    );
}

#[test]
fn resize_area_stays_left_to_right() {
    let ctx = Context::default();

    let _ = run_resize(&ctx, 0.0, vec![]);
    let snap = run_resize(&ctx, 0.1, vec![]);
    // The region is anchored at the left side of the panel:
    assert!(
        (snap.rect.left() - 8.0).abs() < 0.6,
        "region left edge: {:?}",
        snap.rect
    );
    assert!(
        (snap.rect.width() - 200.0).abs() < 0.6,
        "region width: {:?}",
        snap.rect
    );

    // Grab the bottom-right corner and drag it 30 points to the right:
    let corner_center = egui::pos2(
        snap.rect.right() - 0.5 * snap.corner_size,
        snap.rect.bottom() - 0.5 * snap.corner_size,
    );
    let _ = run_resize(
        &ctx,
        0.2,
        vec![
            egui::Event::PointerMoved(corner_center),
            egui::Event::PointerButton {
                pos: corner_center,
                button: egui::PointerButton::Primary,
                pressed: true,
                modifiers: Default::default(),
            },
        ],
    );
    let _ = run_resize(
        &ctx,
        0.3,
        vec![egui::Event::PointerMoved(egui::pos2(
            corner_center.x + 15.0,
            corner_center.y,
        ))],
    );
    let _ = run_resize(
        &ctx,
        0.4,
        vec![egui::Event::PointerMoved(egui::pos2(
            corner_center.x + 30.0,
            corner_center.y,
        ))],
    );
    let _ = run_resize(
        &ctx,
        0.5,
        vec![egui::Event::PointerButton {
            pos: egui::pos2(corner_center.x + 30.0, corner_center.y),
            button: egui::PointerButton::Primary,
            pressed: false,
            modifiers: Default::default(),
        }],
    );
    let _ = run_resize(&ctx, 0.6, vec![]);
    let snap2 = run_resize(&ctx, 0.7, vec![]);

    assert!(
        (snap2.rect.width() - 230.0).abs() < 0.6,
        "width should grow by 30: {:?}",
        snap2.rect
    );
    assert!(
        (snap2.rect.left() - 8.0).abs() < 0.6,
        "left edge stays anchored: {:?}",
        snap2.rect
    );
}

#[test]
fn popup_menu_follows_the_widget_layout_direction() {
    for layout_is_rtl in [true, false] {
        // Global style is the opposite direction of the local layout:
        let ctx = Context::default();
        ctx.set_right_to_left(!layout_is_rtl);

        let mut button_rect = Rect::NOTHING;
        let mut item_rect = None;
        for frame in 0..3 {
            let mut output = ctx.run_ui(
                egui::RawInput {
                    time: Some(f64::from(frame) * 0.1),
                    ..Default::default()
                },
                |ui| {
                    CentralPanel::default().show(ui, |ui| {
                        let layout = if layout_is_rtl {
                            egui::Layout::right_to_left(egui::Align::TOP)
                        } else {
                            egui::Layout::left_to_right(egui::Align::TOP)
                        };
                        ui.with_layout(layout, |ui| {
                            let response = ui.button("قائمة");
                            button_rect = response.rect;
                            egui::Popup::menu(&response).open(true).show(|ui| {
                                let item = ui.button("خيار طويل جدا يتجاوز عرض الزر");
                                item_rect = Some(item.rect);
                            });
                        });
                    });
                },
            );
            output.textures_delta.clear();
        }
        let item = item_rect.expect("the popup menu is open");
        if layout_is_rtl {
            assert!(
                item.right() <= button_rect.right() + 1.0,
                "the popup stays left of the right edge of the button: {item:?} vs {button_rect:?}"
            );
            assert!(
                item.left() < button_rect.left() - 10.0,
                "a long popup grows leftwards: {item:?} vs {button_rect:?}"
            );
        } else {
            assert!(
                item.left() >= button_rect.left() - 1.0,
                "the popup starts at the left edge of the button: {item:?} vs {button_rect:?}"
            );
            assert!(
                item.right() > button_rect.right() + 10.0,
                "a long popup grows rightwards: {item:?} vs {button_rect:?}"
            );
        }
    }
}

#[test]
fn popup_direction_follows_container_and_interact_responses() {
    // Global style is left-to-right; only the local layout is right-to-left:
    let ctx = Context::default();
    let mut label_anchor = Rect::NOTHING;
    let mut container_anchor = Rect::NOTHING;
    let mut label_item = None;
    let mut container_item = None;
    for frame in 0..3 {
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(f64::from(frame) * 0.1),
                ..Default::default()
            },
            |ui| {
                CentralPanel::default().show(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        let label = ui.label("منطقة");
                        label_anchor = label.rect;
                        let label_response = label.interact(egui::Sense::click());
                        egui::Popup::menu(&label_response).open(true).show(|ui| {
                            let item = ui.button("خيار طويل جدا يتجاوز عرض الزر");
                            label_item = Some(item.rect);
                        });

                        let container = ui
                            .horizontal(|ui| {
                                ui.label("صف");
                            })
                            .response
                            .interact(egui::Sense::click());
                        container_anchor = container.rect;
                        egui::Popup::menu(&container).open(true).show(|ui| {
                            let item = ui.button("خيار طويل جدا يتجاوز عرض الزر");
                            container_item = Some(item.rect);
                        });
                    });
                });
            },
        );
        output.textures_delta.clear();
    }

    for (name, anchor, item) in [
        (
            "label.interact",
            label_anchor,
            label_item.expect("label popup is open"),
        ),
        (
            "container response",
            container_anchor,
            container_item.expect("container popup is open"),
        ),
    ] {
        assert!(
            item.right() <= anchor.right() + 1.0,
            "{name}: popup stays left of the right edge of the widget: {item:?} vs {anchor:?}"
        );
        assert!(
            item.left() < anchor.left() - 10.0,
            "{name}: a long popup grows leftwards: {item:?} vs {anchor:?}"
        );
    }
}

#[test]
fn labeled_combo_box_follows_local_right_to_left_layout() {
    // Global style is left-to-right; only the local layout is right-to-left:
    let ctx = Context::default();
    let mut button_rect = Rect::NOTHING;
    let mut item_rect = None;

    for frame in 0..4 {
        let events = if frame == 1 {
            let pos = button_rect.center();
            vec![
                egui::Event::PointerMoved(pos),
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: true,
                    modifiers: Default::default(),
                },
                egui::Event::PointerButton {
                    pos,
                    button: egui::PointerButton::Primary,
                    pressed: false,
                    modifiers: Default::default(),
                },
            ]
        } else {
            vec![]
        };
        let mut output = ctx.run_ui(
            egui::RawInput {
                time: Some(f64::from(frame) * 0.1),
                events,
                ..Default::default()
            },
            |ui| {
                CentralPanel::default().show(ui, |ui| {
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::TOP), |ui| {
                        let response = egui::ComboBox::new("rtl_combo_label", "اختر")
                            .width(80.0)
                            .selected_text("اختر")
                            .show_ui(ui, |ui| {
                                let item =
                                    ui.selectable_label(false, "خيار طويل جدا يتجاوز عرض الزر");
                                item_rect = Some(item.rect);
                            });
                        button_rect = response.response.rect;
                    });
                });
            },
        );
        output.textures_delta.clear();
    }

    let item = item_rect.expect("the combo popup is open after a click");
    assert!(
        item.right() <= button_rect.right() + 1.0,
        "the popup stays left of the right edge of the button: {item:?} vs {button_rect:?}"
    );
    assert!(
        item.left() < button_rect.left() - 10.0,
        "a long popup grows leftwards: {item:?} vs {button_rect:?}"
    );
}
