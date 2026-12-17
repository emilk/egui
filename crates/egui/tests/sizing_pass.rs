//! Sizing mode defaults, inheritance, and layout behavior.

use egui::{Align, Area, Context, Id, Layout, Pos2, Rect, Ui, UiBuilder, Vec2};

#[test]
fn root_sizing_mode_defaults_to_false() {
    let ctx = Context::default();
    let mut output = ctx.run_ui(Default::default(), |_| {
        for (name, builder, expected) in [
            ("default", UiBuilder::new(), false),
            ("opt_out", UiBuilder::new().no_sizing_pass(), false),
            ("sizing", UiBuilder::new().sizing_pass(), true),
        ] {
            let root = Ui::new(ctx.clone(), Id::unique(name), builder);
            assert_eq!(root.is_sizing_pass(), expected, "{name}");
        }
    });
    output.textures_delta.clear();
}

#[test]
fn children_inherit_and_override_sizing_mode() {
    let ctx = Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        assert!(!ui.new_child(UiBuilder::new()).is_sizing_pass());

        let mut sizing = ui.new_child(UiBuilder::new().sizing_pass());
        assert!(sizing.is_sizing_pass());
        assert!(sizing.new_child(UiBuilder::new()).is_sizing_pass());

        let mut normal = sizing.new_child(UiBuilder::new().no_sizing_pass());
        assert!(!normal.is_sizing_pass());
        assert!(!normal.new_child(UiBuilder::new()).is_sizing_pass());

        // A descendant can enable sizing again after an ancestor opted out.
        assert!(
            normal
                .new_child(UiBuilder::new().sizing_pass())
                .is_sizing_pass()
        );
    });
    output.textures_delta.clear();
}

#[test]
fn sizing_opt_out_preserves_requested_layout_and_widget_widths() {
    let ctx = Context::default();
    let mut output = ctx.run_ui(Default::default(), |ui| {
        let rect = Rect::from_min_size(ui.cursor().min, Vec2::new(248.0, 90.0));
        let mut parent = ui.new_child(UiBuilder::new().sizing_pass().max_rect(rect));
        let builder = UiBuilder::new()
            .max_rect(rect)
            .layout(Layout::top_down(Align::Center).with_cross_justify(true));
        let mut inherited = parent.new_child(builder.clone());
        assert!(!inherited.layout().cross_justify);
        assert_eq!(inherited.layout().cross_align, Align::Min);
        assert_eq!(inherited.separator().rect.width(), 0.0);
        let mut child = parent.new_child(builder.no_sizing_pass());
        assert!(child.layout().cross_justify);
        assert_eq!(child.layout().cross_align, Align::Center);
        assert_eq!(child.separator().rect.width(), 248.0);
        // Opting out does not reconstruct a layout already adjusted in an ancestor.
        let descendant = inherited.new_child(UiBuilder::new().no_sizing_pass());
        assert_eq!(descendant.layout(), inherited.layout());
    });
    output.textures_delta.clear();
}

/// A root [`Ui`] created in a sizing pass must measure the contents, even if its
/// layout is centered or justified: the sizing pass is documented as having no
/// centered or justified layouts, but that was only applied to child UIs.
#[test]
fn root_ui_in_sizing_pass_uses_minimal_layout() {
    let ctx = Context::default();
    let max_rect = Rect::from_min_size(Pos2::ZERO, Vec2::new(200.0, 100.0));
    let mut output = ctx.run_ui(Default::default(), |_ui| {
        for (name, layout) in [
            ("centered", Layout::top_down(Align::Center)),
            ("justified", Layout::top_down_justified(Align::Min)),
        ] {
            let mut root = Ui::new(
                ctx.clone(),
                Id::unique(name),
                UiBuilder::new()
                    .max_rect(max_rect)
                    .layout(layout)
                    .sizing_pass(),
            );
            let (_, rect) = root.allocate_space(Vec2::new(30.0, 20.0));
            assert_eq!(
                rect.size(),
                Vec2::new(30.0, 20.0),
                "a sizing-pass root Ui stretched its widget in a {name} layout"
            );
        }
    });
    output.textures_delta.clear();
}

/// [`Area`] uses a root [`Ui`] for its sizing pass, so a centered or justified
/// area layout must still shrink to its contents instead of staying at
/// [`egui::Spacing::default_area_size`].
#[test]
fn area_in_sizing_pass_shrinks_to_content_for_centered_and_justified_layouts() {
    fn settled_area_width(layout: Layout) -> f32 {
        let ctx = Context::default();
        let mut width = 0.0;
        for _ in 0..3 {
            let mut output = ctx.run_ui(Default::default(), |ui| {
                let response = Area::new(ui.make_persistent_id("area"))
                    .layout(layout)
                    .show(ui.ctx(), |ui| {
                        ui.label("hello");
                    });
                width = response.response.rect.width();
            });
            output.textures_delta.clear();
        }
        width
    }

    let plain = settled_area_width(Layout::top_down(Align::Min));
    assert_eq!(settled_area_width(Layout::top_down(Align::Center)), plain);
    assert_eq!(
        settled_area_width(Layout::top_down_justified(Align::Min)),
        plain
    );
}
