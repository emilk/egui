//! [`GridStyle`]: how grids look.

use crate::{Ui, ecolor::Color32};

use super::table_style::optional_ui;

/// How a [`crate::Grid`] looks.
///
/// The space between cells comes from [`crate::style::Spacing::item_spacing`],
/// unless overridden with [`crate::Grid::cell_margin`].
///
/// Use the accessors on [`crate::style::Visuals`], like [`crate::style::Visuals::grid_stripe_fill`],
/// to read the fields that fall back to other colors.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct GridStyle {
    /// Give odd rows the [`Self::stripe_fill`] background?
    ///
    /// Can be overridden per grid with [`crate::Grid::striped`].
    pub striped: bool,

    /// Background of odd rows in a striped grid.
    ///
    /// Defaults to [`crate::style::Visuals::faint_bg_color`].
    pub stripe_fill: Option<Color32>,
}

impl Default for GridStyle {
    /// Same as [`Self::DEFAULT`].
    fn default() -> Self {
        Self::DEFAULT
    }
}

impl GridStyle {
    /// The default of [`crate::style::Visuals::grid`]: no stripes.
    pub const DEFAULT: Self = Self {
        striped: false,
        stripe_fill: None,
    };

    /// Show an editor for the style, e.g. to try out different looks.
    pub fn ui(&mut self, ui: &mut Ui) {
        let Self {
            striped,
            stripe_fill,
        } = self;

        let faint_bg_color = ui.visuals().faint_bg_color;

        ui.checkbox(striped, "Striped by default");

        ui.horizontal(|ui| {
            ui.label("Stripe fill");
            optional_ui(ui, stripe_fill, faint_bg_color, |ui, c| {
                ui.color_edit_button_srgba(c);
            });
        });
    }
}
