//! Regression test: a slider over a high-to-low range must still report a valid
//! (min <= max) numeric extent to AccessKit.

use egui::{Context, RawInput, Role, Slider};

#[test]
fn reversed_range_reports_sorted_bounds_to_accesskit() {
    let ctx = Context::default();
    ctx.enable_accesskit();
    let mut value = 50.0;

    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.add(Slider::new(&mut value, 100.0..=0.0).text("reversed"));
    });
    output.textures_delta.clear();

    let update = output
        .platform_output
        .accesskit_update
        .expect("AccessKit should produce a tree update");

    let slider = update
        .nodes
        .iter()
        .map(|(_, node)| node)
        .find(|node| node.role() == Role::Slider)
        .expect("the slider should have an AccessKit node");

    assert_eq!(
        slider.min_numeric_value(),
        Some(0.0),
        "the reported minimum must be the low end of the range"
    );
    assert_eq!(
        slider.max_numeric_value(),
        Some(100.0),
        "the reported maximum must be the high end of the range"
    );
}
