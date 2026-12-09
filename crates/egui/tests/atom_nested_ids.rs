//! Nested atom widgets must each get their own [`egui::Id`].

use egui::{Atom, Button, ContainerAtom, Context, RawInput, Sense, WidgetAtom};

fn nested_containers_ui(ui: &mut egui::Ui) {
    ui.add(Button::new((
        Atom::container(ContainerAtom::new(Atom::widget(
            WidgetAtom::new("first").sense(Sense::click()),
        ))),
        Atom::container(ContainerAtom::new(Atom::widget(
            WidgetAtom::new("second").sense(Sense::click()),
        ))),
    )));
}

/// Widgets nested in sibling containers used to all fall back to the same
/// `Ui::next_auto_id().with(idx)`, so they shared one id: only one of them was
/// hoverable/focusable/clickable, and debug builds reported an id clash.
#[test]
fn nested_widget_atoms_in_sibling_containers_get_unique_ids() {
    let ctx = Context::default();
    ctx.options_mut(|options| options.warn_on_id_clash = true);

    let output = ctx.run_ui(RawInput::default(), nested_containers_ui);

    let id_clash_texts: Vec<String> = output
        .shapes
        .iter()
        .filter_map(|clipped| match &clipped.shape {
            egui::epaint::Shape::Text(text) => Some(text.galley.text().to_owned()),
            _ => None,
        })
        .filter(|text| text.contains('\u{1f525}'))
        .collect();
    output.drop_without_applying_deltas();

    assert!(
        id_clash_texts.is_empty(),
        "nested widget atoms share an id: {id_clash_texts:?}"
    );
}
