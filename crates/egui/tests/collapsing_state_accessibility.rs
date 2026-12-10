//! The toggle button of [`CollapsingState::show_header`] must be exposed to accessibility tools.
//!
//! [`CollapsingState::show_header`] is what [`egui::CollapsingHeader::custom`] uses, and its
//! toggle is a focusable, clickable widget. Before this test it had no role, no name and no
//! expanded state in the AccessKit tree, so a screen reader could not tell what it does or
//! whether the section was open.

use egui::{
    Context, Event, Id, Modifiers, PointerButton, Pos2, RawInput, Rect, Role, accesskit::Node,
    accesskit::TreeUpdate, collapsing_header::CollapsingState, vec2,
};

fn input(events: Vec<Event>) -> RawInput {
    RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(300.0, 200.0))),
        events,
        ..Default::default()
    }
}

fn node(update: &TreeUpdate, id: Id) -> &Node {
    update
        .nodes
        .iter()
        .find_map(|(node_id, node)| (*node_id == id.accesskit_id()).then_some(node))
        .expect("no AccessKit node for the collapsing toggle")
}

#[test]
fn show_header_toggle_is_an_accessible_disclosure() {
    let ctx = Context::default();
    ctx.enable_accesskit();

    let mut toggle_id = Id::NULL;
    let mut toggle_rect = Rect::NOTHING;

    // Frame 1: collapsed.
    let out = ctx.run_ui(input(vec![]), |ui| {
        let id = ui.make_persistent_id("collapsing_state");
        toggle_id = id;
        let (toggle, _, _) = CollapsingState::load_with_default_open(ui.ctx(), id, false)
            .show_header(ui, |ui| {
                ui.label("Header");
            })
            .body(|_| {});
        toggle_rect = toggle.rect;
    });
    {
        let update = out
            .platform_output
            .accesskit_update
            .as_ref()
            .expect("AccessKit was enabled, so there must be a tree update");
        let toggle = node(update, toggle_id);
        assert_eq!(toggle.role(), Role::DisclosureTriangle);
        assert_eq!(toggle.label(), Some("Expand"));
        assert_eq!(toggle.is_expanded(), Some(false));
    }
    out.drop_without_applying_deltas();

    // Frame 2: click the toggle.
    let press = Event::PointerButton {
        pos: toggle_rect.center(),
        button: PointerButton::Primary,
        pressed: true,
        modifiers: Modifiers::default(),
    };
    let release = Event::PointerButton {
        pos: toggle_rect.center(),
        button: PointerButton::Primary,
        pressed: false,
        modifiers: Modifiers::default(),
    };
    let mut open = false;
    let events = vec![Event::PointerMoved(toggle_rect.center()), press, release];
    let out = ctx.run_ui(input(events), |ui| {
        let id = ui.make_persistent_id("collapsing_state");
        let header =
            CollapsingState::load_with_default_open(ui.ctx(), id, false).show_header(ui, |ui| {
                ui.label("Header");
            });
        open = header.is_open();
        header.body(|_| {});
    });
    {
        let update = out.platform_output.accesskit_update.as_ref().unwrap();
        let toggle = node(update, toggle_id);
        assert!(open, "clicking the toggle should open the section");
        assert_eq!(toggle.label(), Some("Collapse"));
        assert_eq!(toggle.is_expanded(), Some(true));
    }
    out.drop_without_applying_deltas();

    // Frame 3: the open state is remembered, and so is the reported expanded state.
    let mut open = false;
    let out = ctx.run_ui(input(vec![]), |ui| {
        let id = ui.make_persistent_id("collapsing_state");
        let header =
            CollapsingState::load_with_default_open(ui.ctx(), id, false).show_header(ui, |ui| {
                ui.label("Header");
            });
        open = header.is_open();
        header.body(|_| {});
    });
    {
        let update = out.platform_output.accesskit_update.as_ref().unwrap();
        let toggle = node(update, toggle_id);
        assert!(open);
        assert_eq!(toggle.label(), Some("Collapse"));
        assert_eq!(toggle.is_expanded(), Some(true));
    }
    out.drop_without_applying_deltas();
}
