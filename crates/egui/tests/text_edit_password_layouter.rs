//! A password [`TextEdit`] must never show its contents.
//!
//! [`TextEdit::password`] promises to hide the letters from view, but a custom
//! [`TextEdit::layouter`] receives the raw text buffer and lays it out itself.
//! Masking therefore has to win over the custom layouter.

use egui::{Color32, Context, FontId, RawInput, Rect, TextEdit, Ui, pos2, vec2};

/// Lay out the text buffer as-is, like a syntax highlighter would.
fn plain_layouter(
    ui: &Ui,
    buffer: &dyn egui::TextBuffer,
    wrap_width: f32,
) -> std::sync::Arc<egui::Galley> {
    let mut job = egui::text::LayoutJob::single_section(
        buffer.as_str().to_owned(),
        egui::text::TextFormat::simple(FontId::default(), Color32::WHITE),
    );
    job.wrap.max_width = wrap_width;
    ui.fonts_mut(|fonts| fonts.layout_job(job))
}

/// The text of the galley a `TextEdit` would paint.
fn shown_text(password: bool) -> String {
    let ctx = Context::default();
    let mut text = "hunter2".to_owned();
    let mut layouter = plain_layouter;
    let mut shown = String::new();
    let mut output = ctx.run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 300.0))),
            ..Default::default()
        },
        |ui| {
            let output = TextEdit::singleline(&mut text)
                .password(password)
                .layouter(&mut layouter)
                .show(ui);
            shown = output.galley.text().to_owned();
        },
    );
    output.textures_delta.clear(); // No renderer here to consume the font atlas.
    shown
}

#[test]
fn a_custom_layouter_does_not_show_a_password() {
    let mask = egui::epaint::text::PASSWORD_REPLACEMENT_CHAR;
    assert_eq!(
        shown_text(true),
        mask.to_string().repeat("hunter2".chars().count()),
        "a password must stay masked even when a custom layouter is set"
    );
    assert_eq!(
        shown_text(false),
        "hunter2",
        "sanity check: a normal text edit shows the text"
    );
}
