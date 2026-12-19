//! Tests the accesskit accessibility output of egui.

use accesskit_consumer::common_filter_with_root_exception;
use egui::{
    CentralPanel, Context, Panel, RawInput, Ui, Window,
    accesskit::{Action, NodeId, Orientation, Point, Role, TreeUpdate},
    containers::menu::MenuButton,
};
use egui_kittest::{
    Harness,
    kittest::{NodeT as _, Queryable as _},
};

/// Baseline test that asserts there are no spurious nodes in the
/// accesskit output when the ui is empty.
///
/// This gives reasonable certainty that any nodes appearing in the other accesskit outputs
/// are put there because of the widgets rendered.
#[test]
fn empty_ui_should_return_tree_with_only_root_window() {
    let output = accesskit_output_single_egui_frame(|_ui| {
        // Nothing here beyond the default empty UI
    });

    assert_eq!(
        output.nodes.len(),
        2,
        "Expected the root node and the top level Ui; found: {output:#?}",
    );

    assert_eq!(
        output
            .nodes
            .iter()
            .filter(|(_, n)| n.role() == Role::GenericContainer)
            .count(),
        1,
        "Expected a single Ui as a GenericContainer node.",
    );

    let (id, root) = &output.nodes[0];

    assert_eq!(*id, output.tree.unwrap().root);
    assert_eq!(root.role(), Role::Window);
}

#[test]
fn button_node() {
    let button_text = "This is a test button!";

    let output = accesskit_output_single_egui_frame(|ui| {
        CentralPanel::default().show(ui, |ui| ui.button(button_text));
    });

    let (_, button) = output
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Button)
        .expect("Button should exist in the accesskit output");

    assert_eq!(button.label(), Some(button_text));
    assert!(!button.is_disabled());
}

#[test]
fn disabled_button_node() {
    let button_text = "This is a test button!";

    let output = accesskit_output_single_egui_frame(|ui| {
        CentralPanel::default().show(ui, |ui| {
            ui.add_enabled(false, egui::Button::new(button_text))
        });
    });

    let (_, button) = output
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Button)
        .expect("Button should exist in the accesskit output");

    assert_eq!(button.label(), Some(button_text));
    assert!(button.is_disabled());
}

#[test]
fn toggle_button_node() {
    let button_text = "A toggle button";

    let mut selected = false;
    let output = accesskit_output_single_egui_frame(|ui| {
        CentralPanel::default().show(ui, |ui| ui.toggle_value(&mut selected, button_text));
    });

    let (_, toggle) = output
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Button)
        .expect("Toggle button should exist in the accesskit output");

    assert_eq!(toggle.label(), Some(button_text));
    assert!(!toggle.is_disabled());
}

/// Selectable text used to overwrite the role reported by the widget with
/// [`Role::Label`], so a link was indistinguishable from static text.
#[test]
fn selectable_text_keeps_the_role_of_the_widget() {
    let output = accesskit_output_single_egui_frame(|ui| {
        assert!(
            ui.style().interaction.selectable_labels,
            "This test is about the selectable-label code path"
        );
        CentralPanel::default().show(ui, |ui| {
            ui.label("A label");
            ui.add(egui::Link::new("A link"));
            let mut text = "Some text".to_owned();
            ui.add(egui::TextEdit::multiline(&mut text));
        });
    });

    let role_of = |label: &str| {
        output
            .nodes
            .iter()
            .find(|(_, node)| node.label() == Some(label))
            .map(|(_, node)| node.role())
    };

    assert_eq!(role_of("A link"), Some(Role::Link));

    // A label has no `label`, only a value, so look it up by role instead:
    assert_eq!(
        output
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::Label)
            .count(),
        1,
        "Only the label itself should be a `Label`; found: {output:#?}"
    );

    assert_eq!(
        output
            .nodes
            .iter()
            .filter(|(_, node)| node.role() == Role::MultilineTextInput)
            .count(),
        1,
        "The multiline `TextEdit` should keep its refined role; found: {output:#?}"
    );
}

#[test]
fn multiple_disabled_widgets() {
    let output = accesskit_output_single_egui_frame(|ui| {
        CentralPanel::default().show(ui, |ui| {
            ui.add_enabled_ui(false, |ui| {
                let _ = ui.button("Button 1");
                let _ = ui.button("Button 2");
                let _ = ui.button("Button 3");
            })
        });
    });

    assert_eq!(
        output
            .nodes
            .iter()
            .filter(|(_, node)| node.is_disabled())
            .count(),
        3,
        "All widgets should be disabled."
    );
}

#[test]
fn window_children() {
    let ctx = Context::default();
    ctx.enable_accesskit();

    let mut run_ui = |ui: &mut Ui| {
        let mut open = true;
        Window::new("test window")
            .open(&mut open)
            .resizable(false)
            .show(ui.ctx(), |ui| {
                let _ = ui.button("A button");
            });
    };

    // The first frame is an invisible sizing pass, which is not exposed to accessibility:
    let mut output = ctx.run_ui(RawInput::default(), &mut run_ui);
    output.textures_delta.clear(); // Don't panic on drop with unapplied deltas
    let output = output
        .platform_output
        .accesskit_update
        .expect("Missing accesskit update");
    assert!(
        !output
            .nodes
            .iter()
            .any(|(_, node)| node.label() == Some("A button")),
        "Invisible sizing pass should not be exposed to accessibility"
    );

    let mut output = ctx.run_ui(RawInput::default(), &mut run_ui);
    output.textures_delta.clear();
    let output = output
        .platform_output
        .accesskit_update
        .expect("Missing accesskit update");

    let root = output.tree.as_ref().map(|tree| tree.root).unwrap();

    let window_id = assert_window_exists(&output, "test window", root);
    assert_button_exists(&output, "A button", window_id);
    assert_button_exists(&output, "Close window", window_id);
    assert_button_exists(&output, "Hide", window_id);
}

#[test]
fn central_panel_is_a_pane() {
    let output = accesskit_output_single_egui_frame(|ui| {
        CentralPanel::default().show(ui, |ui| ui.label("Hello"));
    });

    assert!(
        output
            .nodes
            .iter()
            .any(|(_, node)| node.role() == Role::Pane),
        "The panel should be a Pane, not an anonymous container; found: {output:#?}",
    );
}

#[test]
fn menu_links_to_the_button_that_opened_it() {
    let mut harness = Harness::new_ui(|ui| {
        MenuButton::new("File").ui(ui, |ui| {
            let _ = ui.button("Open");
        });
    });

    harness.get_by_label("File").click();
    harness.run();

    let button = harness.get_by_role_and_label(Role::Button, "File");
    let menu = harness.get_by_role(Role::Menu);
    assert_eq!(
        menu.accesskit_node().data().popup_for(),
        Some(button.accesskit_node().locate().0)
    );
    menu.get_by_label("Open");
}

#[test]
fn hit_testing_prefers_a_menu_item_over_the_button_behind_it() {
    let mut harness = Harness::new_ui(|ui| {
        MenuButton::new("File").ui(ui, |ui| {
            let _ = ui.button("Open");
        });
        let _ = ui.add_sized([160.0, 24.0], egui::Button::new("Toolbar action"));
    });

    harness.get_by_label("File").click();
    harness.run();

    let item = harness.get_by_label("Open");
    let toolbar = harness.get_by_label("Toolbar action");
    let point = item.rect().center();
    assert!(toolbar.rect().contains(point));
    let hit = harness
        .kittest_state()
        .root()
        .node_at_point(
            Point::new(point.x.into(), point.y.into()),
            &common_filter_with_root_exception,
        )
        .expect("there are two buttons at this point");
    assert_eq!(hit.label().as_deref(), Some("Open"));
}

#[test]
fn hit_testing_prefers_a_menu_over_an_area_shown_after_it() {
    let mut harness = Harness::new_ui(|ui| {
        MenuButton::new("File").ui(ui, |ui| {
            let _ = ui.button("Open");
        });
        egui::Area::new(egui::Id::unique("toolbar"))
            .fixed_pos(egui::pos2(0.0, 20.0))
            .show(ui, |ui| {
                let _ = ui.add_sized([160.0, 50.0], egui::Button::new("Toolbar action"));
            });
    });

    harness.get_by_label("File").click();
    harness.run();

    let item = harness.get_by_label("Open");
    let point = item.rect().center();
    assert!(
        harness
            .get_by_label("Toolbar action")
            .rect()
            .contains(point)
    );
    let hit = harness
        .kittest_state()
        .root()
        .node_at_point(
            Point::new(point.x.into(), point.y.into()),
            &common_filter_with_root_exception,
        )
        .expect("there are two buttons at this point");
    assert_eq!(hit.id(), item.accesskit_node().id());
}

#[test]
fn combo_box_popup_is_a_list_box() {
    let mut harness = Harness::new_ui(|ui| {
        egui::ComboBox::from_label("Fruit")
            .selected_text("Apple")
            .show_ui(ui, |ui| {
                let _ = ui.selectable_label(false, "Apple");
            });
    });

    harness.get_by_role(Role::ComboBox).click();
    harness.run();

    harness.get_by_role(Role::ListBox).get_by_label("Apple");
}

/// The tooltip text describes the widget, and the tooltip itself hangs under it.
#[test]
fn tooltip_hangs_under_its_widget() {
    let mut harness = Harness::new_ui(|ui| {
        ui.ctx()
            .global_style_mut(|style| style.interaction.tooltip_delay = 0.0);
        let _ = ui.button("Hover me").on_hover_text("Some help");
    });

    harness.get_by_label("Hover me").hover();
    harness.run();

    let button = harness.get_by_role_and_label(Role::Button, "Hover me");
    assert_eq!(
        button.accesskit_node().description(),
        Some("Some help".to_owned())
    );
    button.get_by_role(Role::Tooltip).get_by_label("Some help");
}

/// An icon-only button has no text of its own, so the tooltip text becomes its name.
#[test]
fn tooltip_text_names_an_unnamed_widget() {
    let mut harness = Harness::new_ui(|ui| {
        let _ = ui.add(egui::Button::new("")).on_hover_text("Play");
    });
    harness.run();

    harness.get_by_role_and_label(Role::Button, "Play");
}

fn accesskit_output_single_egui_frame(run_ui: impl FnMut(&mut Ui)) -> TreeUpdate {
    let ctx = Context::default();
    // Disable animations, so we do not need to wait for animations to end to see the result.
    ctx.global_style_mut(|style| style.animation_time = 0.0);
    ctx.enable_accesskit();

    let mut output = ctx.run_ui(RawInput::default(), run_ui);
    output.textures_delta.clear(); // Don't panic on drop with unapplied deltas

    output
        .platform_output
        .accesskit_update
        .expect("Missing accesskit update")
}

/// <https://github.com/emilk/egui/issues/8557>
#[test]
fn resizable_side_panel_exposes_resize_handle() {
    let output = accesskit_output_single_egui_frame(|ui| {
        Panel::left("test_panel").resizable(true).show(ui, |ui| {
            ui.label("Panel content");
        });
    });

    let (_, handle) = output
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Splitter)
        .expect("Panel resize handle should be exposed as a splitter node");

    assert_eq!(handle.label(), Some("Resize panel"));
    // The divider of a left/right panel is a vertical splitter:
    assert_eq!(handle.orientation(), Some(Orientation::Vertical));
    // The value is the panel size as a fraction of the available space,
    // and the bounds are the reachable sizes (`min_size`/`max_size`) on the same scale:
    let min = handle
        .min_numeric_value()
        .expect("Splitter should have a min");
    let max = handle
        .max_numeric_value()
        .expect("Splitter should have a max");
    let value = handle
        .numeric_value()
        .expect("Splitter should announce the current panel size");
    assert!(
        0.0 <= min && min < value && value < max && max <= 1.0,
        "Expected 0 <= min < value < max <= 1, got min={min} value={value} max={max}"
    );

    for action in [Action::Increment, Action::Decrement, Action::SetValue] {
        assert!(
            handle.supports_action(action),
            "Splitter should support {action:?}"
        );
    }
}

/// `Increment`/`Decrement` are only offered when the panel can actually move that way.
///
/// <https://github.com/emilk/egui/issues/8557>
#[test]
fn fixed_size_panel_resize_handle_offers_no_increment_or_decrement() {
    let output = accesskit_output_single_egui_frame(|ui| {
        Panel::left("test_panel")
            .resizable(true)
            .exact_size(200.0)
            .show(ui, |ui| {
                ui.label("Panel content");
            });
    });

    let (_, handle) = output
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Splitter)
        .expect("Panel resize handle should be exposed as a splitter node");

    assert!(handle.supports_action(Action::SetValue));
    assert!(
        !handle.supports_action(Action::Increment),
        "A panel at its max size cannot grow"
    );
    assert!(
        !handle.supports_action(Action::Decrement),
        "A panel at its min size cannot shrink"
    );
}

/// <https://github.com/emilk/egui/issues/8557>
#[test]
fn resizable_top_bottom_panel_exposes_horizontal_resize_handle() {
    let output = accesskit_output_single_egui_frame(|ui| {
        Panel::top("test_panel").resizable(true).show(ui, |ui| {
            ui.label("Panel content");
        });
    });

    let (_, handle) = output
        .nodes
        .iter()
        .find(|(_, node)| node.role() == Role::Splitter)
        .expect("Panel resize handle should be exposed as a splitter node");

    assert_eq!(handle.label(), Some("Resize panel"));
    // The divider of a top/bottom panel is a horizontal splitter:
    assert_eq!(handle.orientation(), Some(Orientation::Horizontal));
}

/// The handle rect is the split position expanded by the grab radius,
/// so track the center of the strip.
#[track_caller]
fn left_panel_split_pos(harness: &Harness<'_>) -> f32 {
    let rect = harness
        .get_by_role_and_label(Role::Splitter, "Resize panel")
        .rect();
    f32::midpoint(rect.min.x, rect.max.x)
}

/// <https://github.com/emilk/egui/issues/8557>
#[test]
fn resizable_panel_can_be_resized_via_accesskit_actions() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui(|ui| {
            Panel::left("test_panel").resizable(true).show(ui, |ui| {
                // Panels only grow if the contents use the available space:
                ui.take_available_space();
                ui.label("Panel content");
            });
        });
    harness.run();

    let initial_split = left_panel_split_pos(&harness);

    harness
        .get_by_role_and_label(Role::Splitter, "Resize panel")
        .increment_accesskit();
    harness.run();

    let grown_split = left_panel_split_pos(&harness);
    assert!(
        initial_split < grown_split,
        "Increment should move the split outward, got {initial_split} -> {grown_split}"
    );

    harness
        .get_by_role_and_label(Role::Splitter, "Resize panel")
        .set_value_accesskit(0.5);
    harness.run();

    let half_split = left_panel_split_pos(&harness);
    let expected_split = 800.0 * 0.5;
    assert!(
        (half_split - expected_split).abs() < 1.0,
        "SetValue should move the split to half the available space, got {half_split}"
    );

    harness
        .get_by_role_and_label(Role::Splitter, "Resize panel")
        .decrement_accesskit();
    harness.run();

    let shrunk_split = left_panel_split_pos(&harness);
    assert!(
        shrunk_split < half_split,
        "Decrement should move the split inward, got {half_split} -> {shrunk_split}"
    );
}

/// The grab handle of a fully collapsed panel lets assistive technologies
/// pull the panel open, mirroring the drag-to-expand gesture.
///
/// <https://github.com/emilk/egui/issues/8557>
#[test]
fn collapsed_panel_can_be_expanded_via_accesskit_action() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui_state(
            |ui, expanded| {
                Panel::left("test_panel")
                    .resizable(true)
                    .show_collapsible(ui, expanded, |ui| {
                        ui.take_available_space();
                        ui.label("Panel content");
                    });
            },
            true,
        );
    harness.run();

    *harness.state_mut() = false;
    harness.run();

    // Fully collapsed: only the grab handle remains.
    harness
        .get_by_role_and_label(Role::Splitter, "Resize panel")
        .increment_accesskit();
    harness.run();

    assert!(
        *harness.state(),
        "Increment on the collapsed panel's resize handle should expand the panel"
    );
}

/// `Decrement` past the minimum size collapses the panel,
/// mirroring the drag-to-collapse gesture.
///
/// <https://github.com/emilk/egui/issues/8557>
#[test]
fn collapsible_panel_can_be_collapsed_via_accesskit_action() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui_state(
            |ui, expanded| {
                Panel::left("test_panel")
                    .resizable(true)
                    .min_size(100.0)
                    .default_size(100.0)
                    .show_collapsible(ui, expanded, |ui| {
                        ui.take_available_space();
                        ui.label("Panel content");
                    });
            },
            true,
        );
    harness.run();

    let handle = harness.get_by_role_and_label(Role::Splitter, "Resize panel");
    assert!(
        handle
            .accesskit_node()
            .data()
            .supports_action(Action::Decrement),
        "An expanded collapsible panel at its min size can still be collapsed"
    );
    handle.decrement_accesskit();
    harness.run();

    assert!(
        !*harness.state(),
        "Decrement past the min size should collapse the panel"
    );
}

/// In `show_switched`, the collapsed panel shares the resize handle with the
/// expanded one. `Increment` on it must open the expanded panel even when the
/// collapsed panel has a fixed size, just like dragging past its `max_size` does.
///
/// <https://github.com/emilk/egui/issues/8557>
#[test]
fn switched_panel_can_be_expanded_via_accesskit_action() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(800.0, 600.0))
        .build_ui_state(
            |ui, expanded| {
                Panel::show_switched(
                    ui,
                    expanded,
                    Panel::left("collapsed").resizable(true).exact_size(24.0),
                    Panel::left("expanded").resizable(true),
                    |ui, _| {
                        ui.take_available_space();
                        ui.label("Panel content");
                    },
                );
            },
            false,
        );
    harness.run();

    let handle = harness.get_by_role_and_label(Role::Splitter, "Resize panel");
    assert!(
        handle
            .accesskit_node()
            .data()
            .supports_action(Action::Increment),
        "The collapsed panel's handle should offer to expand it"
    );
    handle.increment_accesskit();
    harness.run();

    assert!(
        *harness.state(),
        "Increment on the collapsed panel's resize handle should expand the panel"
    );
}

#[track_caller]
fn assert_button_exists(tree: &TreeUpdate, label: &str, parent: NodeId) {
    let (node_id, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| {
            !node.is_hidden() && node.role() == Role::Button && node.label() == Some(label)
        })
        .expect("No visible button with that label exists.");

    assert_parent_child(tree, parent, *node_id);
}

#[track_caller]
fn assert_window_exists(tree: &TreeUpdate, title: &str, parent: NodeId) -> NodeId {
    let (node_id, _) = tree
        .nodes
        .iter()
        .find(|(_, node)| {
            !node.is_hidden() && node.role() == Role::Window && node.label() == Some(title)
        })
        .expect("No visible window with that title exists.");

    assert_parent_child(tree, parent, *node_id);

    *node_id
}

#[track_caller]
fn assert_parent_child(tree: &TreeUpdate, parent_id: NodeId, child: NodeId) {
    assert!(
        has_child_recursively(tree, parent_id, child),
        "Node is not a child of the given parent."
    );
}

fn has_child_recursively(tree: &TreeUpdate, parent: NodeId, child: NodeId) -> bool {
    let (_, parent) = tree
        .nodes
        .iter()
        .find(|(id, _)| id == &parent)
        .expect("Parent does not exist.");

    for &c in parent.children() {
        if c == child || has_child_recursively(tree, c, child) {
            return true;
        }
    }

    false
}

/// A `Ui`, an area and a popup can be named, and then found by that name.
#[test]
fn named_ui_area_and_popup() {
    let mut harness = Harness::new_ui(|ui| {
        ui.scope_builder(
            egui::UiBuilder::new().accessibility_label("Toolbox"),
            |ui| {
                let _ = ui.button("Hammer");
            },
        );

        egui::Area::new(egui::Id::unique("area"))
            .accessible_name("Floating notes")
            .show(ui.ctx(), |ui| {
                ui.label("A note");
            });

        let response = ui.button("Open");
        egui::Popup::from_response(&response)
            .open(true)
            .accessible_name("Options")
            .show(|ui| {
                let _ = ui.button("Option A");
            });
    });
    harness.run();

    harness.get_by_label("Toolbox").get_by_label("Hammer");
    harness
        .get_by_label("Floating notes")
        .get_by_label("A note");
    harness
        .get_by_role_and_label(Role::Dialog, "Options")
        .get_by_label("Option A");
}

/// Every resize handle of a window is named, so a screen reader can tell the eight apart
/// and the harness' accessibility check is satisfied.
#[test]
fn window_resize_handles_are_named() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui(|ui| {
            egui::Window::new("My window")
                .resizable(true)
                .show(ui.ctx(), |ui| {
                    ui.label("Contents");
                });
        });
    harness.run();

    for name in [
        "Resize window left edge",
        "Resize window right edge",
        "Resize window top edge",
        "Resize window bottom edge",
        "Resize window top-left corner",
        "Resize window top-right corner",
        "Resize window bottom-left corner",
        "Resize window bottom-right corner",
    ] {
        harness.get_by_role_and_label(Role::Splitter, name);
    }
}

/// An area can take a role of its own, e.g. a toast is an alert.
#[test]
fn area_with_a_role() {
    let mut harness = Harness::new_ui(|ui| {
        egui::Area::new(egui::Id::unique("toast"))
            .role(Role::Alert)
            .accessible_name("Saved")
            .show(ui.ctx(), |ui| {
                ui.label("The file was saved");
            });
    });
    harness.run();
    harness
        .get_by_role_and_label(Role::Alert, "Saved")
        .get_by_label("The file was saved");
}

/// `ScrollIntoView` on a sensed `Ui` uses its final rect, not the `Rect::NOTHING` it first registers with.
#[test]
fn sensed_ui_can_be_scrolled_into_view() {
    let mut harness = Harness::builder()
        .with_size(egui::vec2(400.0, 300.0))
        .build_ui_state(
            |ui, rect: &mut egui::Rect| {
                egui::ScrollArea::vertical().show(ui, |ui| {
                    ui.allocate_space(egui::vec2(ui.available_width(), 1500.0));
                    let response = ui
                        .scope_builder(egui::UiBuilder::new().sense(egui::Sense::click()), |ui| {
                            ui.label("Section");
                        })
                        .response;
                    response
                        .widget_info(|| egui::WidgetInfo::labeled(Role::Button, true, "Header"));
                    *rect = response.rect;
                });
            },
            egui::Rect::NOTHING,
        );
    harness.run();

    harness.get_by_label("Header").scroll_to_me();
    harness.run();

    let rect = *harness.state();
    assert!(
        0.0 <= rect.min.y && rect.max.y <= 300.0,
        "not scrolled into view: {rect:?}"
    );
}

/// <https://github.com/emilk/egui/issues/8699>
#[test]
fn text_edit_value_can_be_set_via_accesskit_without_focus() {
    let mut harness = Harness::builder().build_ui_state(
        |ui, text: &mut String| {
            ui.name_inputs("Filter", |ui| ui.text_edit_singleline(text));
        },
        "old".to_owned(),
    );
    harness.run();
    assert!(!harness.get_by_role(Role::TextInput).is_focused());

    harness
        .get_by_role(Role::TextInput)
        .set_text_value_accesskit("new\nvalue");
    harness.run();

    assert_eq!(
        harness.state(),
        "new value",
        "SetValue should replace the text, turning newlines into spaces in a single-line field"
    );
    assert_eq!(
        harness.get_by_role(Role::TextInput).value().as_deref(),
        Some("new value")
    );
}

#[test]
fn text_edit_set_value_respects_char_limit() {
    let mut harness = Harness::builder().build_ui_state(
        |ui, text: &mut String| {
            ui.name_inputs("Filter", |ui| {
                ui.add(egui::TextEdit::singleline(text).char_limit(3))
            });
        },
        String::new(),
    );
    harness.run();

    harness
        .get_by_role(Role::TextInput)
        .set_text_value_accesskit("abcdef");
    harness.run();

    assert_eq!(harness.state(), "abc");
}

#[test]
fn text_edit_selected_text_can_be_replaced_via_accesskit() {
    let mut harness = Harness::builder().build_ui_state(
        |ui, text: &mut String| {
            ui.name_inputs("Filter", |ui| ui.text_edit_singleline(text));
        },
        "ab".to_owned(),
    );
    harness.run();
    harness.get_by_role(Role::TextInput).focus();
    harness.run();

    // Focusing puts the cursor at the end, so this inserts there:
    harness
        .get_by_role(Role::TextInput)
        .replace_selected_text_accesskit("c");
    harness.run();

    assert_eq!(harness.state(), "abc");
}

#[test]
fn only_editable_text_edits_offer_text_actions() {
    let output = accesskit_output_single_egui_frame(|ui| {
        CentralPanel::default().show(ui, |ui| {
            let mut editable = "editable".to_owned();
            ui.text_edit_singleline(&mut editable);
            let mut read_only = "read only";
            ui.add(egui::TextEdit::singleline(&mut read_only));
        });
    });

    let text_input = |value: &str| {
        output
            .nodes
            .iter()
            .map(|(_, node)| node)
            .find(|node| node.role() == Role::TextInput && node.value() == Some(value))
            .unwrap_or_else(|| panic!("No text input with value {value:?}; found: {output:#?}"))
    };

    let editable = text_input("editable");
    assert!(!editable.is_read_only());
    assert!(editable.supports_action(Action::SetValue));
    assert!(editable.supports_action(Action::ReplaceSelectedText));

    let read_only = text_input("read only");
    assert!(read_only.is_read_only());
    assert!(!read_only.supports_action(Action::SetValue));
    assert!(!read_only.supports_action(Action::ReplaceSelectedText));
}
