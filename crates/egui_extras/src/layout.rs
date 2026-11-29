use egui::epaint::MarginF32;
use egui::{
    IdSalt, Margin, Pos2, Rect, Response, Sense, StrokeKind, Ui, UiBuilder, Vec2,
    emath::GuiRounding as _,
};

#[derive(Clone, Copy)]
pub(crate) enum CellSize {
    /// Absolute size in points
    Absolute(f32),

    /// Take all available space
    Remainder,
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

    /// Is this the first row of the body?
    pub(crate) first_body_row: bool,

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
            first_body_row: body_row_index == 0,
            bottom,
        }
    }
}

/// Where a cell is in a [`crate::Table`].
///
/// Decides which lines of [`egui::style::TableStyle`] the cell paints.
#[derive(Clone, Copy, Default)]
pub(crate) struct TableCellPosition {
    pub(crate) row: TableRowPosition,
    pub(crate) first_col: bool,
    pub(crate) last_col: bool,

    /// Is the line on the left a resize line, which the table paints over the whole column?
    pub(crate) resize_line_left: bool,

    /// The full widths of the lines on the edges of the cell.
    pub(crate) lines: MarginF32,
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
    /// Zero in a [`crate::Table`], which pads its cells with [`Self::cell_margin`] instead.
    spacing: Vec2,

    /// Space inside each cell, around its contents. Only used in tables.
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

    /// A row of a [`crate::Table`]: the cells touch,
    /// and [`egui::style::TableStyle::cell_margin`] is added around the size of each cell.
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

    /// The rect of the next cell, in cell coordinates: including `lines` and [`Self::cell_margin`]
    /// around the given content size (see [`crate::Table`]).
    ///
    /// Cells never overlap: each line between two cells is inside exactly one of them.
    ///
    /// Rounded to the ui grid.
    fn cell_rect(&self, width: &CellSize, height: &CellSize, lines: MarginF32) -> Rect {
        let margin = self.cell_margin.sum() + lines.sum();
        Rect {
            min: self.cursor,
            max: Pos2 {
                x: match width {
                    CellSize::Absolute(width) => self.cursor.x + width + margin.x,
                    CellSize::Remainder => self.rect.right(),
                },
                y: match height {
                    CellSize::Absolute(height) => self.cursor.y + height + margin.y,
                    CellSize::Remainder => self.rect.bottom(),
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
        self.set_pos(self.cell_rect(&width, &height, MarginF32::ZERO));
    }

    /// This is the innermost part of [`crate::Table`] and [`crate::Strip`].
    ///
    /// `width` and `height` are content sizes (see [`crate::Table`]).
    ///
    /// Return the used content rect (`min_rect`) plus the [`Response`] of the whole cell.
    pub(crate) fn add(
        &mut self,
        flags: StripLayoutFlags,
        width: CellSize,
        height: CellSize,
        child_ui_id_salt: IdSalt,
        add_cell_contents: impl FnOnce(&mut Ui),
    ) -> (Rect, Response) {
        let lines = flags.table_cell.map_or(MarginF32::ZERO, |cell| cell.lines);
        let cell_rect = self.cell_rect(&width, &height, lines);
        let table_style = self.ui.visuals().table;

        // Make sure we don't have a gap in the stripe/frame/selection background:
        let mut fill_rect = cell_rect.expand2(0.5 * self.spacing).round_ui();

        let mut corner_radius = egui::CornerRadius::ZERO;
        if let Some(cell) = flags.table_cell {
            // Don't paint the margins that stick out of the table:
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

        let resize_line_left = flags.table_cell.is_some_and(|cell| cell.resize_line_left);
        self.paint_table_lines(lines, resize_line_left, fill_rect);
        let cell_margin = self.cell_margin;

        let content_rect = cell_rect - lines - cell_margin;
        let mut child_ui = self.cell(
            flags,
            cell_rect,
            content_rect,
            child_ui_id_salt,
            add_cell_contents,
        );

        let used_content_rect = child_ui.min_rect();
        let used_cell_rect = used_content_rect + cell_margin + lines;

        // Make sure we catch clicks etc on the _whole_ cell, including its margin:
        child_ui.set_min_size(child_ui.max_rect().size());
        if content_rect != cell_rect {
            child_ui.expand_to_include_rect(cell_rect);
        }

        let allocation_rect = if self.ui.is_sizing_pass() {
            if flags.clip {
                // Clipped content must not increase the parent's measured minimum size.
                used_cell_rect.intersect(cell_rect)
            } else {
                used_cell_rect
            }
        } else if flags.clip {
            cell_rect
        } else {
            cell_rect | used_cell_rect
        };

        self.set_pos(allocation_rect);

        self.ui.advance_cursor_after_rect(allocation_rect);

        let response = child_ui.response();

        (used_content_rect, response)
    }

    /// Paint the lines of [`egui::style::TableStyle`] on the edges of a table cell,
    /// inside the cell.
    fn paint_table_lines(&self, lines: MarginF32, resize_line_left: bool, rect: Rect) {
        let table_style = &self.ui.visuals().table;
        let painter = self.ui.painter();

        // The horizontal lines go on top of the column line:
        if 0.0 < lines.left && !resize_line_left {
            let x = rect.left() + 0.5 * lines.left;
            painter.vline(x, rect.y_range(), table_style.column_stroke);
        }
        if 0.0 < lines.top {
            let y = rect.top() + 0.5 * lines.top;
            painter.hline(rect.x_range(), y, table_style.row_stroke);
        }
        if 0.0 < lines.bottom {
            let y = rect.bottom() - 0.5 * lines.bottom;
            painter.hline(rect.x_range(), y, table_style.header_stroke);
        }
    }

    /// Paint [`egui::style::TableStyle::outer_stroke`] around the table.
    ///
    /// Painted after the body, so that the body fills do not cover it.
    pub(crate) fn paint_table_outline(ui: &Ui, table_rect: Rect) {
        let table_style = &ui.visuals().table;
        let painter = ui.painter();
        let rect = table_rect.round_ui();

        // Outside the cells, so that the lines between them stop at the outline:
        painter.rect_stroke(
            rect,
            table_style.corner_radius,
            table_style.outer_stroke,
            StrokeKind::Outside,
        );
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
    /// The Ui is at `content_rect`, and clipped to `cell_rect` (see [`crate::Table`]).
    fn cell(
        &mut self,
        flags: StripLayoutFlags,
        cell_rect: Rect,
        content_rect: Rect,
        child_ui_id_salt: IdSalt,
        add_cell_contents: impl FnOnce(&mut Ui),
    ) -> Ui {
        let child_ui_id = self.ui.scope_id().with(child_ui_id_salt);
        let mut ui_builder = UiBuilder::new()
            .scope_id(child_ui_id)
            .ui_stack_info(egui::UiStackInfo::new(egui::UiKind::TableCell))
            .max_rect(content_rect)
            .layout(self.cell_layout)
            .sense(self.sense);
        if flags.sizing_pass {
            ui_builder = ui_builder.sizing_pass();
        }

        let mut child_ui = self.ui.new_child(ui_builder);

        if flags.clip {
            child_ui.shrink_clip_rect(cell_rect);

            if !child_ui.is_sizing_pass() {
                // Better to truncate (if we can), rather than hard clipping:
                child_ui.style_mut().wrap_mode = Some(egui::TextWrapMode::Truncate);
            }
        }

        if flags.selected {
            let stroke_color = child_ui.style().visuals.selection.stroke.color;
            child_ui.style_mut().visuals.override_text_color = Some(stroke_color);
        }

        if flags.overline {
            child_ui.painter().hline(
                cell_rect.x_range(),
                cell_rect.top(),
                child_ui.visuals().widgets.noninteractive.bg_stroke,
            );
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
