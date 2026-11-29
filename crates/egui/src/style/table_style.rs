//! [`TableStyle`]: how tables look.

use crate::{Grid, Ui, ecolor::Color32};

/// How tables look, e.g. [`crate::Grid`],
/// [`egui_extras::Table`](https://docs.rs/egui_extras/latest/egui_extras/struct.Table.html),
/// and [`egui_table::Table`](https://docs.rs/egui_table/latest/egui_table/struct.Table.html).
///
/// The tables use all fields.
/// [`crate::Grid`] only uses [`Self::striped`] and [`Self::stripe_fill`].
///
/// Use the accessors on [`crate::style::Visuals`], like [`crate::style::Visuals::table_stripe_fill`],
/// to read the fields that fall back to other colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct TableStyle {
    /// Give every other row the [`Self::stripe_fill`] background?
    ///
    /// Some table widgets can override this per table.
    pub striped: bool,

    /// Background of every other row in a striped table.
    ///
    /// Defaults to [`crate::style::Visuals::faint_bg_color`].
    pub stripe_fill: Option<Color32>,

    /// Background of the header row.
    pub header_fill: Color32,

    /// Background of the row under the mouse pointer, in a table that highlights it.
    ///
    /// Defaults to the hovered [`crate::style::WidgetVisuals::bg_fill`].
    pub hovered_row_fill: Option<Color32>,

    /// Background of selected rows.
    ///
    /// Defaults to [`crate::style::Selection::bg_fill`].
    pub selected_row_fill: Option<Color32>,
}

impl Default for TableStyle {
    fn default() -> Self {
        Self {
            striped: false,
            stripe_fill: None,
            header_fill: Color32::TRANSPARENT,
            hovered_row_fill: None,
            selected_row_fill: None,
        }
    }
}

impl TableStyle {
    /// Show an editor for the style, e.g. to try out different looks.
    ///
    /// The fields that fall back to other colors show those colors while unset.
    pub fn ui(&mut self, ui: &mut Ui) {
        let Self {
            striped,
            stripe_fill,
            header_fill,
            hovered_row_fill,
            selected_row_fill,
        } = self;

        fn optional<T: Copy>(
            ui: &mut Ui,
            value: &mut Option<T>,
            default_value: T,
            edit: impl FnOnce(&mut Ui, &mut T),
        ) {
            ui.horizontal(|ui| {
                let mut set = value.is_some();
                ui.checkbox(&mut set, "")
                    .on_hover_text("Unchecked: use the default");
                if set {
                    edit(ui, value.get_or_insert(default_value));
                } else {
                    *value = None;
                    ui.add_enabled_ui(false, |ui| edit(ui, &mut default_value.clone()));
                }
            });
        }

        let visuals = ui.visuals().clone();

        ui.checkbox(striped, "Striped by default");

        Grid::new("table_style")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label("Stripe fill");
                optional(ui, stripe_fill, visuals.faint_bg_color, |ui, c| {
                    ui.color_edit_button_srgba(c);
                });
                ui.end_row();

                ui.label("Header fill");
                ui.color_edit_button_srgba(header_fill);
                ui.end_row();

                ui.label("Hovered row fill");
                optional(
                    ui,
                    hovered_row_fill,
                    visuals.widgets.hovered.bg_fill,
                    |ui, c| {
                        ui.color_edit_button_srgba(c);
                    },
                );
                ui.end_row();

                ui.label("Selected row fill");
                optional(ui, selected_row_fill, visuals.selection.bg_fill, |ui, c| {
                    ui.color_edit_button_srgba(c);
                });
                ui.end_row();
            });
    }
}
