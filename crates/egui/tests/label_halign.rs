//! `Label::halign` must align the text within the space the label was given,
//! also when the surrounding layout justifies the widget.

use std::sync::Arc;

use egui::{
    Align, Context, Direction, FontData, FontDefinitions, FontFamily, Label, Layout, RawInput,
};

fn context_with_a_font() -> Context {
    let ctx = Context::default();
    let mut fonts = FontDefinitions::empty();
    fonts.font_data.insert(
        "hack".to_owned(),
        Arc::new(FontData::from_static(include_bytes!(
            "../../epaint_default_fonts/fonts/Hack-Regular.ttf"
        ))),
    );
    fonts
        .families
        .entry(FontFamily::Proportional)
        .or_default()
        .insert(0, "hack".to_owned());
    ctx.set_fonts(fonts);
    ctx
}

#[test]
fn halign_aligns_within_the_allocated_rect() {
    let ctx = context_with_a_font();
    let mut results = Vec::new();
    let mut output = ctx.run_ui(RawInput::default(), |ui| {
        ui.allocate_ui_with_layout(
            egui::vec2(400.0, 300.0),
            Layout::centered_and_justified(Direction::TopDown),
            |ui| {
                for halign in [Align::LEFT, Align::Center, Align::RIGHT] {
                    let (pos, galley, response) =
                        Label::new("Text").halign(halign).layout_in_ui(ui);
                    let expected_x = match halign {
                        Align::LEFT => response.rect.left(),
                        Align::Center => response.rect.center().x,
                        Align::RIGHT => response.rect.right(),
                    };
                    results.push((halign, pos.x, expected_x, galley.size(), response.rect));
                }
            },
        );
    });
    output.textures_delta.clear();

    for (halign, got, expected, galley_size, response_rect) in results {
        assert!(galley_size.x > 0.0, "the test needs a laid out galley");
        assert!(
            response_rect.width() > galley_size.x,
            "the layout should justify the label: response={response_rect:?} galley={galley_size:?}"
        );
        assert_eq!(
            got, expected,
            "Label::halign({halign:?}) should align within {response_rect:?}"
        );
    }
}
