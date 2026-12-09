//! Text in a nested atom layout must be laid out like text directly in the parent:
//! it inherits the parent's wrap mode, fallback font and fallback text color.

use egui::{
    Atom, AtomExt as _, Button, Color32, ContainerAtom, Context, FontId, FullOutput, RawInput,
    Rect, Shape, TextWrapMode, Ui, WidgetAtom, epaint::TextShape, pos2, vec2,
};

const LONG: &str = "a very long text that will not fit in a narrow atom";

fn run(add_contents: impl FnMut(&mut Ui)) -> FullOutput {
    Context::default().run_ui(
        RawInput {
            screen_rect: Some(Rect::from_min_size(pos2(0.0, 0.0), vec2(400.0, 600.0))),
            ..Default::default()
        },
        add_contents,
    )
}

fn text_shapes(output: &FullOutput) -> impl Iterator<Item = &TextShape> {
    output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            Shape::Text(text) => Some(text),
            _ => None,
        })
}

fn assert_same_size(rects: [Rect; 2]) {
    let (direct, nested) = (rects[0].size(), rects[1].size());
    assert!(
        (direct.x - nested.x).abs() < 1.0 && (direct.y - nested.y).abs() < 1.0,
        "nested atom size {nested:?} differs from the same text laid out directly ({direct:?})",
    );
}

/// `Atom::atom_max_width` must also limit a nested atom, not only plain text.
#[test]
fn nested_atom_respects_atom_max_width() {
    let mut rects = [Rect::NOTHING; 2];
    let output = run(|ui| {
        ui.set_max_width(300.0);
        rects[0] = ui.add(Button::new(LONG.atom_max_width(30.0))).rect;
        rects[1] = ui
            .add(Button::new(
                Atom::container(ContainerAtom::new(LONG)).atom_max_width(30.0),
            ))
            .rect;
    });
    output.drop_without_applying_deltas();

    assert_same_size(rects);
}

/// A `Button` wrap mode must reach text nested in a container.
#[test]
fn nested_atom_respects_parent_wrap_mode() {
    let mut rects = [Rect::NOTHING; 2];
    let output = run(|ui| {
        ui.set_max_width(120.0);
        rects[0] = ui
            .add(Button::new(LONG).wrap_mode(TextWrapMode::Truncate))
            .rect;
        rects[1] = ui
            .add(
                Button::new(Atom::container(ContainerAtom::new(LONG)))
                    .wrap_mode(TextWrapMode::Truncate),
            )
            .rect;
    });
    output.drop_without_applying_deltas();

    assert_same_size(rects);
}

/// The parent's fallback font must apply to text inside a nested atom.
#[test]
fn nested_atom_inherits_fallback_font() {
    let font = FontId::proportional(30.0);
    let output = run(|ui| {
        ui.add(
            WidgetAtom::new(Atom::container(ContainerAtom::new("nested")))
                .fallback_font(font.clone()),
        );
    });
    let painted: Vec<FontId> = text_shapes(&output)
        .map(|text| text.galley.job.sections[0].format.font_id.clone())
        .collect();
    output.drop_without_applying_deltas();

    assert_eq!(painted, vec![font]);
}

/// The parent's fallback text color must apply to text inside a nested atom.
#[test]
fn nested_atom_inherits_fallback_text_color() {
    let color = Color32::RED;
    let output = run(|ui| {
        ui.add(
            WidgetAtom::new(Atom::container(ContainerAtom::new("nested")))
                .fallback_text_color(color),
        );
    });
    let painted: Vec<Color32> = text_shapes(&output)
        .map(|text| text.fallback_color)
        .collect();
    output.drop_without_applying_deltas();

    assert_eq!(painted, vec![color]);
}
