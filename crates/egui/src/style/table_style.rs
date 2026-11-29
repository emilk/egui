//! [`TableStyle`]: how tables look.

use emath::Vec2b;

use crate::{Grid, Margin, Ui, ecolor::Color32};

/// How grids and tables look.
///
/// There is one style for grids ([`crate::style::Visuals::grid`]),
/// and one for tables ([`crate::style::Visuals::table`]).
///
/// [`egui_extras::Table`](https://docs.rs/egui_extras/latest/egui_extras/struct.Table.html)
/// and [`egui_table::Table`](https://docs.rs/egui_table/latest/egui_table/struct.Table.html)
/// use all fields except [`Self::cell_margin`].
/// [`crate::Grid`] only uses [`Self::striped`], [`Self::stripe_fill`], and [`Self::cell_margin`].
///
/// Use the accessors on [`crate::style::Visuals`], like [`crate::style::Visuals::table_stripe_fill`],
/// to read the fields that fall back to other colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct TableStyle {
    /// Give every other row the [`Self::stripe_fill`] background?
    ///
    /// Can be overridden per grid and table.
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

    /// Space around the contents of each cell of a [`crate::Grid`].
    ///
    /// Grids put no other space between their cells,
    /// so this is also the space between the contents of neighboring cells.
    pub cell_margin: Margin,
}

impl Default for TableStyle {
    /// Same as [`Self::TABLE`].
    fn default() -> Self {
        Self::TABLE
    }
}

impl TableStyle {
    /// The parts of `cell_margin` on the outside of the edge cells
    /// that stick out of a table, on the axes where `edge_margin` is `false`.
    pub fn outside_margin(margin: Margin, edge_margin: Vec2b) -> Margin {
        Margin {
            left: if edge_margin.x { 0 } else { margin.left },
            right: if edge_margin.x { 0 } else { margin.right },
            top: if edge_margin.y { 0 } else { margin.top },
            bottom: if edge_margin.y { 0 } else { margin.bottom },
        }
    }
}

impl TableStyle {
    /// The default of [`crate::style::Visuals::grid`]: no stripes.
    pub const GRID: Self = Self {
        striped: false,
        ..Self::TABLE
    };

    /// The default of [`crate::style::Visuals::table`]: striped.
    pub const TABLE: Self = Self {
        striped: true,
        stripe_fill: None,
        header_fill: Color32::TRANSPARENT,
        hovered_row_fill: None,
        selected_row_fill: None,
        cell_margin: Margin::symmetric(4, 2),
    };

    /// Show an editor for the fields that a [`crate::Grid`] uses.
    pub fn grid_ui(&mut self, ui: &mut Ui) {
        let Self {
            striped,
            stripe_fill,
            header_fill: _,
            hovered_row_fill: _,
            selected_row_fill: _,
            cell_margin,
        } = self;

        let faint_bg_color = ui.visuals().faint_bg_color;

        ui.checkbox(striped, "Striped by default");

        ui.horizontal(|ui| {
            ui.label("Stripe fill");
            optional_ui(ui, stripe_fill, faint_bg_color, |ui, c| {
                ui.color_edit_button_srgba(c);
            });
        });

        ui.horizontal(|ui| {
            ui.label("Cell margin");
            ui.add(cell_margin);
        });
    }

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
fn optional_ui<T: Copy>(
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
