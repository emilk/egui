use egui::{
    IdSalt, Margin, Pos2, Rangef, Rect, Response, Sense, Stroke, Ui, UiBuilder, Vec2,
    emath::GuiRounding as _,
};

#[derive(Clone, Copy)]
pub(crate) enum CellSize {
    /// Absolute size in points
    Absolute(f32),

    /// Take all available space
    Remainder,

    /// As big as the contents of the cell
    Content,
}

/// Cells are positioned in two dimensions, cells go in one direction and form lines.
///
/// In a strip there's only one line which goes in the direction of the strip:
///
/// In a horizontal strip, a [`StripLayout`] with horizontal [`CellDirection`] is used.
/// Its cells go from left to right inside this [`StripLayout`].
///
/// In a table there's a [`StripLayout`] for each table row with a horizontal [`CellDirection`].
/// Its cells go from left to right. And the lines go from top to bottom.
pub(crate) enum CellDirection {
    /// Cells go from left to right.
    Horizontal,

    /// Cells go from top to bottom.
    Vertical,
}

/// Where a row is in a [`crate::Table`].
#[derive(Clone, Copy, Default)]
pub(crate) struct TableRowPosition {
    pub(crate) header: bool,

    /// Is this the top row of the table?
    ///
    /// The header, or the first row of the body if there is no header.
    pub(crate) top: bool,

    /// The last row of the body, if known.
    pub(crate) bottom: bool,
}

impl TableRowPosition {
    /// A row of the body.
    ///
    /// `body_row_index` counts all rows of the body, also those added by earlier calls.
    pub fn body(has_header: bool, body_row_index: usize, bottom: bool) -> Self {
        Self {
            header: false,
            top: !has_header && body_row_index == 0,
            bottom,
        }
    }
}

/// The gap before a table column, in points.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) enum ColumnSeparator {
    #[default]
    None,

    /// Painted for each cell, using the row's column stroke color.
    Fixed(f32),

    /// Painted once for the full table height, with interaction feedback.
    Resize(f32),
}

impl ColumnSeparator {
    pub fn width(self) -> f32 {
        match self {
            Self::None => 0.0,
            Self::Fixed(width) | Self::Resize(width) => width,
        }
    }
}

/// Where a cell is in a [`crate::Table`].
#[derive(Clone, Copy, Default)]
pub(crate) struct TableCellPosition {
    pub(crate) row: TableRowPosition,
    pub(crate) first_col: bool,
    pub(crate) last_col: bool,

    /// Separator between this cell and the previous one.
    pub(crate) separator_left: ColumnSeparator,
}

/// Flags used by [`StripLayout::add`].
#[derive(Clone, Copy, Default)]
pub(crate) struct StripLayoutFlags {
    pub(crate) clip: bool,
    pub(crate) striped: bool,
    pub(crate) hovered: bool,
    pub(crate) selected: bool,
    pub(crate) overline: bool,

    /// Set for table cells, which are styled with [`egui::style::TableStyle`].
    pub(crate) table_cell: Option<TableCellPosition>,

    /// Used when we want to accurately measure the size of this cell.
    pub(crate) sizing_pass: bool,
}

/// Positions cells in [`CellDirection`] and starts a new line on [`StripLayout::end_line`]
pub struct StripLayout<'l> {
    pub(crate) ui: &'l mut Ui,
    direction: CellDirection,
    pub(crate) rect: Rect,
    pub(crate) cursor: Pos2,

    /// Keeps track of the max used position,
    /// so we know how much space we used.
    max: Pos2,

    cell_layout: egui::Layout,
    sense: Sense,

    /// Space between cells.
    ///
    /// [`egui::Spacing::item_spacing`] in a [`crate::Strip`].
    /// Zero in a [`crate::Table`], where the gaps between the cells are as wide as the lines
    /// in them: see [`TableCellPosition::separator_left`] and [`Self::add_row_line`].
    spacing: Vec2,

    /// Space between the inner and the outer rect of each cell. Only used in tables.
    cell_margin: Margin,

    /// The margins of the edge cells that stick out of the table.
    /// Nothing is painted there. Only used in tables.
    outside: Margin,
}

impl<'l> StripLayout<'l> {
    pub(crate) fn new(
        ui: &'l mut Ui,
        direction: CellDirection,
        cell_layout: egui::Layout,
        sense: Sense,
    ) -> Self {
        let rect = ui.available_rect_before_wrap();
        let pos = rect.left_top();
        let spacing = ui.spacing().item_spacing;

        Self {
            ui,
            direction,
            rect,
            cursor: pos,
            max: pos,
            cell_layout,
            sense,
            spacing,
            cell_margin: Margin::ZERO,
            outside: Margin::ZERO,
        }
    }

    /// The rows of a [`crate::Table`]:
    /// [`egui::style::TableStyle::cell_margin`] is added around the size of each cell.
    ///
    /// `outside` is the part of the margins of the edge cells that sticks out of the table.
    pub(crate) fn new_table_row(
        ui: &'l mut Ui,
        cell_layout: egui::Layout,
        sense: Sense,
        outside: Margin,
    ) -> Self {
        let cell_margin = ui.visuals().table.cell_margin;
        Self {
            spacing: Vec2::ZERO,
            cell_margin,
            outside,
            ..Self::new(ui, CellDirection::Horizontal, cell_layout, sense)
        }
    }

    /// The outer rect of the next cell: [`Self::cell_margin`] around the given inner size
    /// (see [`crate::TableBuilder`]).
    ///
    /// Rounded to the ui grid.
    fn outer_rect(&self, width: &CellSize, height: &CellSize) -> Rect {
        let margin = self.cell_margin.sum();
        Rect {
            min: self.cursor,
            max: Pos2 {
                x: match width {
                    CellSize::Absolute(width) => self.cursor.x + width + margin.x,
                    CellSize::Remainder => self.rect.right(),
                    CellSize::Content => self.cursor.x + margin.x,
                },
                y: match height {
                    CellSize::Absolute(height) => self.cursor.y + height + margin.y,
                    CellSize::Remainder => self.rect.bottom(),
                    CellSize::Content => self.cursor.y + margin.y,
                },
            },
        }
        // Column widths can be anything, but the cells should be aligned to the ui grid:
        .round_ui()
    }

    fn set_pos(&mut self, rect: Rect) {
        self.max.x = self.max.x.max(rect.right());
        self.max.y = self.max.y.max(rect.bottom());

        match self.direction {
            CellDirection::Horizontal => {
                self.cursor.x = rect.right() + self.spacing.x;
            }
            CellDirection::Vertical => {
                self.cursor.y = rect.bottom() + self.spacing.y;
            }
        }
    }

    pub(crate) fn empty(&mut self, width: CellSize, height: CellSize) {
        self.set_pos(self.outer_rect(&width, &height));
    }

    /// This is the innermost part of [`crate::Table`] and [`crate::Strip`].
    ///
    /// `width` and `height` are inner sizes (see [`crate::TableBuilder`]).
    ///
    /// Return the used inner rect (`min_rect`) plus the [`Response`] of the whole cell.
    pub(crate) fn add(
        &mut self,
        flags: StripLayoutFlags,
        width: CellSize,
        height: CellSize,
        child_ui_id_salt: IdSalt,
        add_cell_contents: impl FnOnce(&mut Ui),
    ) -> (Rect, Response) {
        let separator = flags
            .table_cell
            .map_or(ColumnSeparator::None, |cell| cell.separator_left);
        let gap_left = separator.width();
        self.cursor.x += gap_left;
        let outer_rect = self.outer_rect(&width, &height);
        let table_style = self.ui.visuals().table;

        // Make sure we don't have a gap in the stripe/frame/selection background:
        let mut fill_rect = outer_rect.expand2(0.5 * self.spacing).round_ui();
        fill_rect.min.x -= gap_left;

        let mut corner_radius = egui::CornerRadius::ZERO;
        if let Some(cell) = flags.table_cell {
            // With `edge_margin` off, the outer margins of the edge cells stick out of the table.
            // Don't paint those. (With `edge_margin` on, `outside` is zero.)
            if cell.first_col {
                fill_rect.min.x += f32::from(self.outside.left);
            }
            if cell.last_col {
                fill_rect.max.x -= f32::from(self.outside.right);
            }
            if cell.row.top {
                fill_rect.min.y += f32::from(self.outside.top);
            }
            if cell.row.bottom {
                fill_rect.max.y -= f32::from(self.outside.bottom);
            }

            // Round the corners of the table, inside the outline:
            let radius = table_style.corner_radius;
            let corner = |is_corner: bool, r: u8| if is_corner { r } else { 0 };
            corner_radius = egui::CornerRadius {
                nw: corner(cell.row.top && cell.first_col, radius.nw),
                ne: corner(cell.row.top && cell.last_col, radius.ne),
                sw: corner(cell.row.bottom && cell.first_col, radius.sw),
                se: corner(cell.row.bottom && cell.last_col, radius.se),
            };

            if cell.row.header {
                self.ui
                    .painter()
                    .rect_filled(fill_rect, corner_radius, table_style.header_fill);
            }
        }

        let visuals = self.ui.visuals();
        let fill = if flags.selected {
            Some(visuals.table_selected_row_fill())
        } else if flags.hovered && self.sense.interactive() {
            Some(visuals.table_hovered_row_fill())
        } else {
            None
        };
        if flags.striped {
            self.ui
                .painter()
                .rect_filled(fill_rect, corner_radius, visuals.table_stripe_fill());
        }
        if let Some(fill) = fill {
            self.ui
                .painter()
                .rect_filled(fill_rect, corner_radius, fill);
        }

        let stroke = Stroke::new(gap_left, table_style.column_stroke.color);
        if matches!(separator, ColumnSeparator::Fixed(_)) && !stroke.is_empty() {
            let x = fill_rect.left() + 0.5 * gap_left;
            self.ui.painter().vline(x, fill_rect.y_range(), stroke);
        }
        if flags.overline {
            self.ui.painter().hline(
                fill_rect.x_range(),
                outer_rect.top(),
                visuals.widgets.noninteractive.bg_stroke,
            );
        }
        let cell_margin = self.cell_margin;

        // Never clip the contents where the cell is sized by them:
        let mut clip_rect = outer_rect;
        if matches!(width, CellSize::Content) {
            clip_rect.set_right(f32::INFINITY);
        }
        if matches!(height, CellSize::Content) {
            clip_rect.set_bottom(f32::INFINITY);
        }

        let inner_rect = outer_rect - cell_margin;
        let mut child_ui = self.cell(
            flags,
            clip_rect,
            inner_rect,
            child_ui_id_salt,
            add_cell_contents,
        );

        let used_inner_rect = child_ui.min_rect();
        let used_outer_rect = used_inner_rect + cell_margin;

        // Make sure we catch clicks etc on the _whole_ cell, including its margin:
        child_ui.expand_to_include_rect(outer_rect);

        let allocation_rect = if self.ui.is_sizing_pass() {
            if flags.clip {
                // Clipped content must not increase the parent's measured minimum size.
                used_outer_rect.intersect(clip_rect)
            } else {
                used_outer_rect
            }
        } else if flags.clip {
            outer_rect | used_outer_rect.intersect(clip_rect)
        } else {
            outer_rect | used_outer_rect
        };

        self.set_pos(allocation_rect);

        self.ui.advance_cursor_after_rect(allocation_rect);

        let response = child_ui.response();

        (used_inner_rect, response)
    }

    /// Add a gap as high as the given line below the last row of a [`crate::Table`],
    /// and paint the line in it, as wide as the rows above it.
    ///
    /// Call this between two rows.
    pub(crate) fn add_row_line(&mut self, stroke: Stroke) {
        if !stroke.is_empty() {
            let x_range = Rangef::new(
                self.rect.left() + f32::from(self.outside.left),
                self.max.x - f32::from(self.outside.right),
            );
            let y = self.cursor.y + 0.5 * stroke.width;
            self.ui.painter().hline(x_range, y, stroke);
        }
        self.cursor.y += stroke.width;
        self.max.y = self.max.y.max(self.cursor.y);
    }

    /// only needed for layouts with multiple lines, like [`Table`](crate::Table).
    pub fn end_line(&mut self) {
        match self.direction {
            CellDirection::Horizontal => {
                self.cursor.y = self.max.y + self.spacing.y;
                self.cursor.x = self.rect.left();
            }
            CellDirection::Vertical => {
                self.cursor.x = self.max.x + self.spacing.x;
                self.cursor.y = self.rect.top();
            }
        }
    }

    /// Skip a lot of space.
    pub(crate) fn skip_space(&mut self, delta: egui::Vec2) {
        let before = self.cursor;
        self.cursor += delta;
        let rect = Rect::from_two_pos(before, self.cursor);
        self.ui.expand_to_include_rect(rect);
    }

    /// Return the Ui to which the contents where added.
    ///
    /// The Ui is at `inner_rect`, and clipped to `clip_rect` (see [`crate::TableBuilder`]).
    fn cell(
        &mut self,
        flags: StripLayoutFlags,
        clip_rect: Rect,
        inner_rect: Rect,
        child_ui_id_salt: IdSalt,
        add_cell_contents: impl FnOnce(&mut Ui),
    ) -> Ui {
        let child_ui_id = self.ui.scope_id().with(child_ui_id_salt);
        let mut ui_builder = UiBuilder::new()
            .scope_id(child_ui_id)
            .ui_stack_info(egui::UiStackInfo::new(egui::UiKind::TableCell))
            .max_rect(inner_rect)
            .layout(self.cell_layout)
            .sense(self.sense);
        if flags.sizing_pass {
            ui_builder = ui_builder.sizing_pass();
        }

        let mut child_ui = self.ui.new_child(ui_builder);

        if flags.clip {
            child_ui.shrink_clip_rect(clip_rect);

            if !child_ui.is_sizing_pass() {
                // Better to truncate (if we can), rather than hard clipping:
                child_ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            }
        }

        if flags.selected {
            let stroke_color = child_ui.style().visuals.selection.stroke.color;
            child_ui.style_mut().visuals.override_text_color = Some(stroke_color);
        }

        add_cell_contents(&mut child_ui);

        child_ui
    }

    /// Allocate the rect in [`Self::ui`] so that the scrollview knows about our size
    pub fn allocate_rect(&mut self) -> Response {
        let mut rect = self.rect;
        rect.set_right(self.max.x);
        rect.set_bottom(self.max.y);

        self.ui.allocate_rect(rect, Sense::hover())
    }
}

#[cfg(test)]
mod tests {
    use super::{CellDirection, StripLayout};

    #[test]
    fn skip_space_expands_ui_without_consuming_widget_id() {
        egui::__run_test_ui(|ui| {
            let mut layout = StripLayout::new(
                ui,
                CellDirection::Horizontal,
                egui::Layout::left_to_right(egui::Align::Center),
                egui::Sense::hover(),
            );
            let next_auto_id = layout.ui.next_auto_id();
            let expected_bottom = layout.cursor.y + 100.0;

            layout.skip_space(egui::vec2(0.0, 100.0));

            assert_eq!(layout.ui.next_auto_id(), next_auto_id);
            assert_eq!(layout.ui.min_rect().bottom(), expected_bottom);
        });
    }
}
