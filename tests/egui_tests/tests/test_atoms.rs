use egui::{
    Align, Atom, AtomExt as _, Button, Direction, Frame, Layout, TextWrapMode, Ui, Vec2,
    WidgetAtom,
    widget_style::{ButtonStyle, StyleArgs},
};
use egui_kittest::{HarnessBuilder, SnapshotResult, SnapshotResults};

/// Two nested [`WidgetAtom`]s without explicit ids must not share an id,
/// or the parent button is only clickable where the last of them is.
#[test]
fn test_button_with_nested_widget_atoms_is_clickable() {
    use egui_kittest::kittest::Queryable as _;

    let mut harness = HarnessBuilder::default().build_ui_state(
        |ui, clicks| {
            // The text lives in the nested atoms, so name the button itself:
            if ui
                .button((WidgetAtom::new("abcdef"), WidgetAtom::new("123")))
                .accessible_name("abcdef 123")
                .clicked()
            {
                *clicks += 1;
            }
        },
        0,
    );

    harness.get_by_role(egui::accesskit::Role::Button).click();
    harness.run();
    assert_eq!(*harness.state(), 1);
}

#[test]
fn test_atoms() {
    let mut results = SnapshotResults::new();

    results.add(single_test("max_width", |ui| {
        ui.add(Button::new((
            "max width not grow".atom_max_width(30.0),
            "other text",
        )));
    }));
    results.add(single_test("max_width_and_grow", |ui| {
        ui.add(Button::new((
            "max width and grow".atom_max_width(30.0).atom_grow(true),
            "other text",
        )));
    }));
    results.add(single_test("shrink_first_text", |ui| {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        ui.add(Button::new(("this should shrink", "this shouldn't")));
    }));
    results.add(single_test("shrink_last_text", |ui| {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        ui.add(Button::new((
            "this shouldn't shrink",
            "this should".atom_shrink(true),
        )));
    }));
    results.add(single_test("grow_all", |ui| {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        ui.add(Button::new((
            "I grow".atom_grow(true),
            "I also grow".atom_grow(true),
            "I grow as well".atom_grow(true),
        )));
    }));
    results.add(single_test("size_max_size", |ui| {
        ui.style_mut().wrap_mode = Some(TextWrapMode::Truncate);
        ui.add(Button::new((
            "size and max size"
                .atom_size(Vec2::new(80.0, 80.0))
                .atom_max_size(Vec2::new(20.0, 20.0)),
            "other text".atom_grow(true),
        )));
    }));
}

/// Text in an atom larger than the text should honor [`AtomExt::atom_align`].
///
/// The atom alignment places the galley as a block.
/// The galley's own `halign` only aligns its rows within that block.
#[test]
fn test_atom_text_alignment() {
    use egui::{Align2, AtomExt as _, text::LayoutJob};

    let mut harness = HarnessBuilder::default().build_ui(|ui| {
        let aligns = [Align::Min, Align::Center, Align::Max];
        for y in aligns {
            ui.horizontal(|ui| {
                for x in aligns {
                    ui.add(Button::new(
                        "Hi".atom_size(Vec2::new(60.0, 40.0))
                            .atom_align(Align2([x, y])),
                    ));
                }
            });
        }

        let mut job = LayoutJob::simple(
            "A left-aligned block\nof centered rows".to_owned(),
            egui::FontId::default(),
            ui.visuals().text_color(),
            f32::INFINITY,
        );
        job.halign = Align::Center;
        ui.add(Button::new(
            job.atom_size(Vec2::new(200.0, 50.0))
                .atom_align(Align2::LEFT_CENTER),
        ));
    });
    harness.fit_contents();

    harness.snapshot("atom_text_alignment");
}

fn single_test(name: &str, mut f: impl FnMut(&mut Ui)) -> SnapshotResult {
    let mut harness = HarnessBuilder::default()
        .with_size(Vec2::new(400.0, 200.0))
        .build_ui(move |ui| {
            ui.label("Normal");
            let normal_width = ui.horizontal(&mut f).response.rect.width();

            ui.label("Justified");
            ui.with_layout(
                Layout::left_to_right(Align::Min).with_main_justify(true),
                &mut f,
            );

            ui.label("Shrunk");
            ui.scope(|ui| {
                ui.set_max_width(normal_width * 0.5);
                f(ui);
            });
        });

    harness.try_snapshot(name)
}

#[test]
fn test_intrinsic_size() {
    let widgets = [Ui::button, Ui::label];

    for widget in widgets {
        let mut intrinsic_size = None;
        for wrapping in [
            TextWrapMode::Extend,
            TextWrapMode::Wrap,
            TextWrapMode::Truncate,
        ] {
            _ = HarnessBuilder::default()
                .with_size(Vec2::new(100.0, 100.0))
                .build_ui(|ui| {
                    ui.style_mut().wrap_mode = Some(wrapping);
                    let response = widget(
                        ui,
                        "Hello world this is a long text that should be wrapped.",
                    );
                    if let Some(current_intrinsic_size) = intrinsic_size {
                        assert_eq!(
                            Some(current_intrinsic_size),
                            response.intrinsic_size(),
                            "For wrapping: {wrapping:?}"
                        );
                    }
                    assert!(
                        response.intrinsic_size().is_some(),
                        "intrinsic_size should be set for `Button`"
                    );
                    intrinsic_size = response.intrinsic_size();
                    if wrapping == TextWrapMode::Extend {
                        assert_eq!(Some(response.rect.size()), response.intrinsic_size());
                    }
                });
        }
    }
}

#[test]
fn test_button_shortcut_text() {
    let mut harness = HarnessBuilder::default().build_ui(|ui| {
        ui.add(egui::Button::new("Click me").shortcut_text(("1", "2", "3")));
    });
    harness.run();
    harness.fit_contents();

    harness.snapshot("button_shortcut");
}

/// Test atom nesting and [`egui::WidgetAtom::direction`].
#[test]
fn test_atom_layout_nesting_and_direction() {
    let mut harness = HarnessBuilder::default().build_ui(|ui| {
        let style = ui.style();
        let canvas_frame = Frame::canvas(style);

        let button_frame = ui
            .get_widget_style::<ButtonStyle>(&StyleArgs {
                classes: &egui::class::Classes::default(),
                state: egui::widget_style::WidgetState::Inactive,
                ctx: ui,
                stack: ui.stack(),
                style,
            })
            .atom_layout
            .frame;

        let row = |direction: Direction| {
            Atom::widget(
                WidgetAtom::new(("one", "two", "three"))
                    .direction(direction)
                    .frame(button_frame),
            )
        };

        WidgetAtom::new((
            Atom::widget(
                WidgetAtom::new((
                    row(Direction::LeftToRight).atom_grow(true),
                    row(Direction::RightToLeft).atom_grow(true),
                ))
                .direction(Direction::TopDown),
            )
            .atom_grow(true),
            row(Direction::TopDown),
            row(Direction::BottomUp),
        ))
        .direction(Direction::LeftToRight)
        .frame(canvas_frame)
        .show(ui);
    });

    harness.fit_contents();

    harness.snapshot("atom_layout_nesting");
}

/// Tests the spacing between galleys.
/// All of these should look the same.
#[test]
fn test_atom_letter_spacing() {
    use egui::WidgetAtom;

    let mut harness = HarnessBuilder::default().build_ui(|ui| {
        ui.add(WidgetAtom::new("1.00x").gap(0.0));
        ui.add(WidgetAtom::new(("1.00", "x")).gap(0.0));
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 0.0;
            ui.label("1.00");
            ui.label("x");
        });
    });
    harness.run();
    harness.fit_contents();

    harness.snapshot("atom_letter_spacing");
}

/// `WidgetAtom::selectable(true)` should opt the layout into click+drag sensing
/// so its text can be selected, while the default layout stays inert.
/// See <https://github.com/emilk/egui/issues/8217>.
#[test]
fn test_atom_selectable_senses_click_and_drag() {
    use egui::{Sense, WidgetAtom};

    let mut captured = (Sense::hover(), Sense::hover());
    {
        let mut harness = HarnessBuilder::default().build_ui(|ui| {
            let selectable = WidgetAtom::new("selectable").selectable(true).show(ui);
            let default = WidgetAtom::new("default").show(ui);
            captured = (selectable.response.sense, default.response.sense);
        });
        harness.run();
    }

    let (selectable_sense, default_sense) = captured;
    assert!(
        selectable_sense.senses_click() && selectable_sense.senses_drag(),
        "a selectable WidgetAtom should sense clicks and drags"
    );
    assert!(
        !default_sense.senses_drag(),
        "a non-selectable WidgetAtom should stay inert"
    );
}

/// Selecting the text of a `selectable` [`egui::WidgetAtom`] and copying it should
/// yield the text, while a non-selectable one yields nothing.
/// See <https://github.com/emilk/egui/issues/8217>.
#[test]
fn test_atom_selectable_text_can_be_copied() {
    use core::cell::Cell;
    use egui::{Event, Modifiers, OutputCommand, PointerButton, Pos2, Rect, WidgetAtom};

    fn copied_text(selectable: bool) -> Option<String> {
        let rect_cell = Cell::new(Rect::NOTHING);
        let mut harness = HarnessBuilder::default()
            .with_size(Vec2::new(400.0, 100.0))
            .build_ui(|ui| {
                let response = WidgetAtom::new("selectable atoms")
                    .selectable(selectable)
                    .show(ui);
                rect_cell.set(response.response.rect);
            });
        harness.run();

        let rect = rect_cell.get();
        let left = Pos2::new(rect.left() + 1.0, rect.center().y);
        let right = Pos2::new(rect.right() - 1.0, rect.center().y);

        // Press at the start of the text and drag to the end to select all of it.
        harness.event(Event::PointerMoved(left));
        harness.event(Event::PointerButton {
            pos: left,
            button: PointerButton::Primary,
            pressed: true,
            modifiers: Modifiers::NONE,
        });
        harness.run();
        harness.event(Event::PointerMoved(right));
        harness.run();

        // Copy, then read back the clipboard command produced by this frame.
        harness.event(Event::Copy);
        harness.step();

        harness
            .output()
            .platform_output
            .commands
            .iter()
            .find_map(|cmd| match cmd {
                OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
    }

    assert_eq!(
        copied_text(true).as_deref(),
        Some("selectable atoms"),
        "selectable atom text should be copyable after selecting it"
    );
    assert_eq!(
        copied_text(false),
        None,
        "non-selectable atom text should not be selectable"
    );
}
