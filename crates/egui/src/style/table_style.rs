//! [`TableStyle`]: how tables look.

use emath::Vec2b;
use epaint::{CornerRadius, Stroke};

use crate::{Grid, Margin, Ui, ecolor::Color32};

/// How tables look, e.g. [`crate::Grid`] and `egui_extras::Table`.
///
/// `egui_extras::Table` uses all fields.
/// [`crate::Grid`] only uses [`Self::striped`], [`Self::stripe_fill`], and [`Self::cell_margin`].
///
/// Use the accessors on [`crate::style::Visuals`], like [`crate::style::Visuals::table_stripe_fill`],
/// to read the fields that fall back to other colors.
///
/// ## For table widgets
/// Each cell has an inner rect for its contents, and an outer rect: the inner rect plus
/// [`Self::cell_margin`].
/// The lines are between the outer rects, so their widths take up space.
/// They are not part of any cell, row, or column.
/// There are no lines on the outer edges of the table: the outline is there instead.
#[derive(Clone, Copy, Debug, PartialEq)]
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

    /// The width and color of the outline around the whole table.
    ///
    /// Like [`crate::Frame::stroke`], the width of the stroke takes up space in the parent [`Ui`],
    /// so a thicker stroke makes the table take up more space.
    #[doc(alias = "border")]
    pub outer_stroke: Stroke,

    /// Corner radius of [`Self::outer_stroke`].
    ///
    /// The row fills are rounded to match in the corners of the table.
    ///
    /// `egui_extras::Table` only rounds the fills of the top row,
    /// and of the last row of `TableBody::rows` and `TableBody::heterogeneous_rows`.
    /// The fills of a last row added with `TableBody::row`,
    /// and of rows scrolled to the edge of the table, keep square corners,
    /// which can stick out of a rounded outline.
    pub corner_radius: CornerRadius,

    /// Line between the header and the body.
    ///
    /// Like all the lines of a table, its width takes up space:
    /// it is between the outer rects of the cells on its two sides.
    /// The row fills do not cover it.
    pub header_stroke: Stroke,

    /// Lines between the rows of the body.
    ///
    /// The width takes up space, like [`Self::header_stroke`], and the row fills do not cover it.
    pub row_stroke: Stroke,

    /// Lines between the columns.
    ///
    /// The width takes up space, like [`Self::header_stroke`].
    /// The lines are painted on top of the row fills, which span the whole row.
    ///
    /// If the column to the left of the line is resizable,
    /// this is ignored and [`Self::resize_stroke`] is used instead.
    pub column_stroke: Stroke,

    /// Line that shows where a resizable column can be dragged, when not hovered or dragged.
    ///
    /// It takes the place of [`Self::column_stroke`] between a resizable column and the next,
    /// and its width takes up space like that of the other lines.
    /// The highlighted width when hovered or dragged takes up no extra space.
    /// After the last column, the line is on the edge of the table, and takes up no space.
    ///
    /// Pass it to [`crate::Ui::resize_line_stroke`] to highlight it like a panel splitter.
    ///
    /// Defaults to the non-interactive [`crate::style::WidgetVisuals::bg_stroke`].
    pub resize_stroke: Option<Stroke>,

    /// Space around the contents of each cell: between its inner and its outer rect.
    ///
    /// Tables and grids put no other space between their cells, except for the lines,
    /// so this is also the space between the contents of neighboring cells.
    pub cell_margin: Margin,
}

impl Default for TableStyle {
    fn default() -> Self {
        Self {
            striped: false,
            stripe_fill: None,
            header_fill: Color32::TRANSPARENT,
            hovered_row_fill: None,
            selected_row_fill: None,
            outer_stroke: Stroke::NONE,
            corner_radius: CornerRadius::ZERO,
            header_stroke: Stroke::NONE,
            row_stroke: Stroke::NONE,
            column_stroke: Stroke::NONE,
            resize_stroke: None,
            cell_margin: Margin::symmetric(4, 2),
        }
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
            outer_stroke,
            corner_radius,
            header_stroke,
            row_stroke,
            column_stroke,
            resize_stroke,
            cell_margin,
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

                ui.label("Outer stroke");
                ui.add(outer_stroke);
                ui.end_row();

                ui.label("Corner radius");
                ui.add(corner_radius);
                ui.end_row();

                ui.label("Header stroke");
                ui.add(header_stroke);
                ui.end_row();

                ui.label("Row stroke");
                ui.add(row_stroke);
                ui.end_row();

                ui.label("Column stroke");
                ui.add(column_stroke);
                ui.end_row();

                ui.label("Resize stroke");
                optional(
                    ui,
                    resize_stroke,
                    visuals.widgets.noninteractive.bg_stroke,
                    |ui, stroke| {
                        ui.add(stroke);
                    },
                );
                ui.end_row();

                ui.label("Cell margin");
                ui.add(cell_margin);
                ui.end_row();
            });
    }
}
