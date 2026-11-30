//! [`TableStyle`]: how tables look.

use crate::{Grid, Margin, Ui, ecolor::Color32};

/// How tables look.
///
/// Used by [`egui_extras::Table`](https://docs.rs/egui_extras/latest/egui_extras/struct.Table.html)
/// and [`egui_table::Table`](https://docs.rs/egui_table/latest/egui_table/struct.Table.html).
/// For [`crate::Grid`], see [`crate::style::GridStyle`].
///
/// Use the accessors on [`crate::style::Visuals`], like [`crate::style::Visuals::table_stripe_fill`],
/// to read the fields that fall back to other colors.
///
/// ## For table widgets
/// Each cell has an inner rect for its contents, and an outer rect: the inner rect plus
/// [`Self::cell_margin`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct TableStyle {
    /// Give odd rows the [`Self::stripe_fill`] background?
    ///
    /// The header counts as row 0, so with a header the first body row is striped.
    ///
    /// Can be overridden per table.
    pub striped: bool,

    /// Background of odd rows in a striped table.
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

    /// Space around the contents of each cell: between its inner and its outer rect.
    ///
    /// Tables put no other space between their cells,
    /// so this is also the space between the contents of neighboring cells.
    pub cell_margin: Margin,
}

impl Default for TableStyle {
    /// Striped.
    fn default() -> Self {
        Self {
            striped: true,
            stripe_fill: None,
            header_fill: Color32::TRANSPARENT,
            hovered_row_fill: None,
            selected_row_fill: None,
            cell_margin: Margin::symmetric(4, 2),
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
            cell_margin,
        } = self;

        let visuals = ui.visuals().clone();

        ui.checkbox(striped, "Striped by default");

        Grid::new("table_style")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label("Stripe fill");
                optional_ui(ui, stripe_fill, visuals.faint_bg_color, |ui, c| {
                    ui.color_edit_button_srgba(c);
                });
                ui.end_row();

                ui.label("Header fill");
                ui.color_edit_button_srgba(header_fill);
                ui.end_row();

                ui.label("Hovered row fill");
                optional_ui(
                    ui,
                    hovered_row_fill,
                    visuals.widgets.hovered.bg_fill,
                    |ui, c| {
                        ui.color_edit_button_srgba(c);
                    },
                );
                ui.end_row();

                ui.label("Selected row fill");
                optional_ui(ui, selected_row_fill, visuals.selection.bg_fill, |ui, c| {
                    ui.color_edit_button_srgba(c);
                });
                ui.end_row();

                ui.label("Cell margin");
                ui.add(cell_margin);
                ui.end_row();
            });
    }
}

/// Edit an optional value, showing `default_value` while it is unset.
pub(super) fn optional_ui<T: Copy>(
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
