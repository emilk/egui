//! Table view with (optional) fixed header and scrolling body.
//! Cell widths are precalculated with given size hints so we can have tables like this:
//! | fixed size | all available space/minimum | 30% of available width | fixed size |
//! Takes all available height, so if you want something below the table, put it in a strip.

use egui::{
    Align, AsIdSalt, IdSalt, Margin, NumExt as _, Rangef, Rect, Response, ScrollArea, Ui, Vec2,
    Vec2b,
    emath::GuiRounding as _,
    scroll_area::{DragScroll, ScrollAreaOutput, ScrollBarVisibility, ScrollSource},
};

use crate::{
    StripLayout,
    layout::{CellSize, StripLayoutFlags, TableCellPosition, TableRowPosition},
};

// -----------------------------------------------------------------=----------

#[derive(Clone, Copy, Debug, PartialEq)]
enum InitialColumnSize {
    /// Absolute size in points
    Absolute(f32),

    /// Base on content
    Automatic(f32),

    /// Take all available space
    Remainder,
}

/// Specifies the properties of a column, like its width range.
///
/// All widths are inner widths: they exclude [`egui::style::TableStyle::cell_margin`]
/// and the lines between the columns (see [`TableBuilder`]).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Column {
    initial_width: InitialColumnSize,

    width_range: Rangef,

    /// Clip contents if too narrow?
    clip: bool,

    resizable: Option<bool>,

    /// If set, we should accurately measure the size of this column this frame
    /// so that we can correctly auto-size it. This is done as a `sizing_pass`.
    auto_size_this_frame: bool,
}

impl Column {
    /// Automatically sized based on content.
    ///
    /// If you have many thousands of rows and are therefore using [`TableBody::rows`]
    /// or [`TableBody::heterogeneous_rows`], then the automatic size will only be based
    /// on the currently visible rows.
    pub fn auto() -> Self {
        Self::auto_with_initial_suggestion(100.0)
    }

    /// Automatically sized.
    ///
    /// The given fallback is a loose suggestion, that may be used to wrap
    /// cell contents, if they contain a wrapping layout.
    /// In most cases though, the given value is ignored.
    pub fn auto_with_initial_suggestion(suggested_width: f32) -> Self {
        Self::new(InitialColumnSize::Automatic(suggested_width))
    }

    /// With this initial width.
    pub fn initial(width: f32) -> Self {
        Self::new(InitialColumnSize::Absolute(width))
    }

    /// Always this exact width, never shrink or grow.
    pub fn exact(width: f32) -> Self {
        Self::new(InitialColumnSize::Absolute(width))
            .range(width..=width)
            .clip(true)
    }

    /// Take all the space remaining after the other columns have
    /// been sized.
    ///
    /// If you have multiple [`Column::remainder`] they all
    /// share the remaining space equally.
    pub fn remainder() -> Self {
        Self::new(InitialColumnSize::Remainder)
    }

    fn new(initial_width: InitialColumnSize) -> Self {
        Self {
            initial_width,
            width_range: Rangef::new(0.0, f32::INFINITY),
            resizable: None,
            clip: false,
            auto_size_this_frame: false,
        }
    }

    /// Can this column be resized by dragging the column separator?
    ///
    /// The resize line ([`egui::style::TableStyle::resize_stroke`]) replaces the column line
    /// to the right of the column.
    /// After the last column, it is on the right edge of the table, and takes up no space.
    ///
    /// If you don't call this, the fallback value of
    /// [`TableBuilder::resizable`] is used (which by default is `false`).
    #[inline]
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = Some(resizable);
        self
    }

    /// If `true`: Allow the column to shrink enough to clip the contents.
    /// If `false`: The column will always be wide enough to contain all its content.
    ///
    /// Clipping can make sense if you expect a column to contain a lot of things,
    /// and you don't want it too take up too much space.
    /// If you turn on clipping you should also consider calling [`Self::at_least`].
    ///
    /// Default: `false`.
    #[inline]
    pub fn clip(mut self, clip: bool) -> Self {
        self.clip = clip;
        self
    }

    /// Won't shrink below this width (in points).
    ///
    /// Default: 0.0
    #[inline]
    pub fn at_least(mut self, minimum: f32) -> Self {
        self.width_range.min = minimum;
        self
    }

    /// Won't grow above this width (in points).
    ///
    /// Default: [`f32::INFINITY`]
    #[inline]
    pub fn at_most(mut self, maximum: f32) -> Self {
        self.width_range.max = maximum;
        self
    }

    /// Allowed range of movement (in points), if in a resizable [`Table`].
    #[inline]
    pub fn range(mut self, range: impl Into<Rangef>) -> Self {
        self.width_range = range.into();
        self
    }

    /// If set, the column will be automatically sized based on the content this frame.
    ///
    /// Do not set this every frame, just on a specific action.
    #[inline]
    pub fn auto_size_this_frame(mut self, auto_size_this_frame: bool) -> Self {
        self.auto_size_this_frame = auto_size_this_frame;
        self
    }

    fn is_auto(&self) -> bool {
        match self.initial_width {
            InitialColumnSize::Automatic(_) => true,
            InitialColumnSize::Absolute(_) | InitialColumnSize::Remainder => false,
        }
    }
}

fn to_sizing(columns: &[Column]) -> crate::sizing::Sizing {
    use crate::Size;

    let mut sizing = crate::sizing::Sizing::default();
    for column in columns {
        let size = match column.initial_width {
            InitialColumnSize::Absolute(width) => Size::exact(width),
            InitialColumnSize::Automatic(suggested_width) => Size::initial(suggested_width),
            InitialColumnSize::Remainder => Size::remainder(),
        }
        .with_range(column.width_range);
        sizing.add(size);
    }
    sizing
}

/// The id of the resize handle to the right of the given column.
fn column_resize_id(state_id: egui::Id, column_index: usize) -> egui::Id {
    state_id.with("resize_column").with(column_index)
}

/// Auto-size the columns whose resize handle was double-clicked.
fn auto_size_double_clicked_columns(ui: &Ui, state_id: egui::Id, columns: &mut [Column]) {
    for (i, column) in columns.iter_mut().enumerate() {
        if let Some(response) = ui.ctx().read_response(column_resize_id(state_id, i))
            && response.double_clicked()
        {
            column.auto_size_this_frame = true;
        }
    }
}

// -----------------------------------------------------------------=----------

struct TableScrollOptions {
    vscroll: bool,
    drag_to_scroll: DragScroll,
    stick_to_bottom: bool,
    scroll_to_row: Option<(usize, Option<Align>)>,
    scroll_offset_y: Option<f32>,
    min_scrolled_height: f32,
    max_scroll_height: f32,
    auto_shrink: Vec2b,
    scroll_bar_visibility: ScrollBarVisibility,
    animated: bool,
}

impl Default for TableScrollOptions {
    fn default() -> Self {
        Self {
            vscroll: true,
            drag_to_scroll: DragScroll::OnTouch,
            stick_to_bottom: false,
            scroll_to_row: None,
            scroll_offset_y: None,
            min_scrolled_height: 200.0,
            max_scroll_height: f32::INFINITY,
            auto_shrink: Vec2b::TRUE,
            scroll_bar_visibility: ScrollBarVisibility::VisibleWhenNeeded,
            animated: true,
        }
    }
}

// -----------------------------------------------------------------=----------

/// Builder for a [`Table`] with (optional) fixed header and scrolling body.
///
/// You must pre-allocate all columns with [`Self::column`]/[`Self::columns`].
///
/// ## Sizes and coordinates
/// Each cell has two rects:
///
/// * **`inner_rect`**: where the cell contents go. This is the [`Ui`] given to your cell closures.
/// * **`outer_rect`**: the `inner_rect` plus [`egui::style::TableStyle::cell_margin`].
///
/// The API uses inner sizes: the column widths, the header height, and the row heights
/// all exclude the margins and the lines.
/// The rects returned by [`TableRow::col`] are inner rects too.
///
/// ## Lines
/// The lines are between the outer rects. They are not part of any cell, row, or column.
/// The width of each line takes up space: it pushes the outer rects on its two sides apart.
///
/// * Between two columns: [`egui::style::TableStyle::column_stroke`].
///   After a resizable column, the resize line ([`egui::style::TableStyle::resize_stroke`])
///   takes its place.
/// * Between two rows of the body: [`egui::style::TableStyle::row_stroke`].
/// * Between the header and the body: [`egui::style::TableStyle::header_stroke`].
///
/// There are no lines on the outer edges of the table.
/// The outline ([`egui::style::TableStyle::outer_stroke`]) is there instead.
/// The one exception is the resize line of a resizable last column:
/// it is painted on the right edge of the table, and takes up no space.
///
/// The fill of a row (stripe, hover, selection, header) covers the outer rects of its cells
/// and the gaps between them, below the column lines. It does not cover the row lines.
///
/// If you have multiple [`Table`]:s in the same [`Ui`]
/// you will need to give them unique id:s by with [`Self::id_salt`].
///
/// ### Example
/// ```
/// # egui::__run_test_ui(|ui| {
/// use egui_extras::{TableBuilder, Column};
/// TableBuilder::new(ui)
///     .column(Column::auto().resizable(true))
///     .column(Column::remainder())
///     .header(20.0, |mut header| {
///         header.col(|ui| {
///             ui.heading("First column");
///         });
///         header.col(|ui| {
///             ui.heading("Second column");
///         });
///     })
///     .body(|mut body| {
///         body.row(30.0, |mut row| {
///             row.col(|ui| {
///                 ui.label("Hello");
///             });
///             row.col(|ui| {
///                 ui.button("world!");
///             });
///         });
///     });
/// # });
/// ```
pub struct TableBuilder<'a> {
    ui: &'a mut Ui,
    id_salt: IdSalt,
    columns: Vec<Column>,
    striped: Option<bool>,
    resizable: bool,
    cell_layout: egui::Layout,
    scroll_options: TableScrollOptions,
    sense: egui::Sense,
    cell_margin: Option<Margin>,
    edge_margin: Vec2b,
}

impl<'a> TableBuilder<'a> {
    pub fn new(ui: &'a mut Ui) -> Self {
        let cell_layout = *ui.layout();
        Self {
            ui,
            id_salt: IdSalt::new("__table_state"),
            columns: Default::default(),
            striped: None,
            resizable: false,
            cell_layout,
            scroll_options: Default::default(),
            sense: egui::Sense::hover(),
            cell_margin: None,
            edge_margin: Vec2b::TRUE,
        }
    }

    /// Give this table a unique salt within the parent [`Ui`].
    ///
    /// This is required if you have multiple tables in the same [`Ui`].
    #[inline]
    pub fn id_salt(mut self, id_salt: impl AsIdSalt) -> Self {
        self.id_salt = IdSalt::new(id_salt);
        self
    }

    /// Give odd rows a striped background, for improved readability.
    ///
    /// The header counts as row 0 here, so with a header the first body row is striped.
    ///
    /// Default is whatever is in [`egui::style::TableStyle::striped`].
    #[inline]
    pub fn striped(mut self, striped: bool) -> Self {
        self.striped = Some(striped);
        self
    }

    /// What should table cells sense for? (default: [`egui::Sense::hover()`]).
    #[inline]
    pub fn sense(mut self, sense: egui::Sense) -> Self {
        self.sense = sense;
        self
    }

    /// The space between the inner and the outer rect of each cell (see [`TableBuilder`]).
    ///
    /// Default: [`egui::style::TableStyle::cell_margin`].
    #[inline]
    pub fn cell_margin(mut self, cell_margin: impl Into<Margin>) -> Self {
        self.cell_margin = Some(cell_margin.into());
        self
    }

    /// Should the table make room for the cell margins on its outside edges?
    ///
    /// If `false` on an axis, the outer margins of the edge cells stick out of the table,
    /// so that the cell contents line up with the content around the table.
    /// Nothing is painted in the margins that stick out.
    ///
    /// Default: `true` on both axes.
    #[inline]
    pub fn edge_margin(mut self, edge_margin: impl Into<Vec2b>) -> Self {
        self.edge_margin = edge_margin.into();
        self
    }

    /// Make the columns resizable by dragging.
    ///
    /// You can set this for individual columns with [`Column::resizable`].
    /// [`Self::resizable`] is used as a fallback for any column for which you don't call
    /// [`Column::resizable`].
    ///
    /// If the _last_ column is [`Column::remainder`], then it won't be resizable
    /// (and instead use up the remainder).
    ///
    /// Default is `false`.
    #[inline]
    pub fn resizable(mut self, resizable: bool) -> Self {
        self.resizable = resizable;
        self
    }

    /// Enable vertical scrolling in body (default: `true`)
    #[inline]
    pub fn vscroll(mut self, vscroll: bool) -> Self {
        self.scroll_options.vscroll = vscroll;
        self
    }

    /// Controls scrolling the table's contents by dragging with the pointer.
    ///
    /// Defaults to [`DragScroll::OnTouch`] — only active when a touch screen is detected.
    ///
    /// See [`ScrollArea::scroll_source`] and [`DragScroll`] for more.
    #[inline]
    pub fn drag_to_scroll(mut self, drag_to_scroll: DragScroll) -> Self {
        self.scroll_options.drag_to_scroll = drag_to_scroll;
        self
    }

    /// Should the scroll handle stick to the bottom position even as the content size changes
    /// dynamically? The scroll handle remains stuck until manually changed, and will become stuck
    /// once again when repositioned to the bottom. Default: `false`.
    #[inline]
    pub fn stick_to_bottom(mut self, stick: bool) -> Self {
        self.scroll_options.stick_to_bottom = stick;
        self
    }

    /// Set a row to scroll to.
    ///
    /// `align` specifies if the row should be positioned in the top, center, or bottom of the view
    /// (using [`Align::TOP`], [`Align::Center`] or [`Align::BOTTOM`]).
    /// If `align` is `None`, the table will scroll just enough to bring the cursor into view.
    ///
    /// See also: [`Self::vertical_scroll_offset`].
    #[inline]
    pub fn scroll_to_row(mut self, row: usize, align: Option<Align>) -> Self {
        self.scroll_options.scroll_to_row = Some((row, align));
        self
    }

    /// Set the vertical scroll offset position, in points.
    ///
    /// See also: [`Self::scroll_to_row`].
    #[inline]
    pub fn vertical_scroll_offset(mut self, offset: f32) -> Self {
        self.scroll_options.scroll_offset_y = Some(offset);
        self
    }

    /// The minimum height of a vertical scroll area which requires scroll bars.
    ///
    /// The scroll area will only become smaller than this if the content is smaller than this
    /// (and so we don't require scroll bars).
    ///
    /// Default: `200.0`.
    #[inline]
    pub fn min_scrolled_height(mut self, min_scrolled_height: f32) -> Self {
        self.scroll_options.min_scrolled_height = min_scrolled_height;
        self
    }

    /// Don't make the scroll area higher than this (add scroll-bars instead!).
    ///
    /// In other words: add scroll-bars when this height is reached.
    /// Default: `f32::INFINITY`.
    #[inline]
    pub fn max_scroll_height(mut self, max_scroll_height: f32) -> Self {
        self.scroll_options.max_scroll_height = max_scroll_height;
        self
    }

    /// For each axis (x,y):
    /// * If true, add blank space outside the table, keeping the table small.
    /// * If false, add blank space inside the table, expanding the table to fit the containing ui.
    ///
    /// Default: `true`.
    ///
    /// See [`ScrollArea::auto_shrink`] for more.
    #[inline]
    pub fn auto_shrink(mut self, auto_shrink: impl Into<Vec2b>) -> Self {
        self.scroll_options.auto_shrink = auto_shrink.into();
        self
    }

    /// Set the visibility of both horizontal and vertical scroll bars.
    ///
    /// With `ScrollBarVisibility::VisibleWhenNeeded` (default), the scroll bar will be visible only when needed.
    #[inline]
    pub fn scroll_bar_visibility(mut self, scroll_bar_visibility: ScrollBarVisibility) -> Self {
        self.scroll_options.scroll_bar_visibility = scroll_bar_visibility;
        self
    }

    /// Should the scroll area animate `scroll_to_*` functions?
    ///
    /// Default: `true`.
    #[inline]
    pub fn animate_scrolling(mut self, animated: bool) -> Self {
        self.scroll_options.animated = animated;
        self
    }

    /// What layout should we use for the individual cells?
    #[inline]
    pub fn cell_layout(mut self, cell_layout: egui::Layout) -> Self {
        self.cell_layout = cell_layout;
        self
    }

    /// Allocate space for one column.
    #[inline]
    pub fn column(mut self, column: Column) -> Self {
        self.columns.push(column);
        self
    }

    /// Allocate space for several columns at once.
    #[inline]
    pub fn columns(mut self, column: Column, count: usize) -> Self {
        for _ in 0..count {
            self.columns.push(column);
        }
        self
    }

    /// Reset all column widths.
    pub fn reset(&self) {
        let state_id = self.ui.scope_id().with(self.id_salt);
        TableState::reset(self.ui, state_id);
    }

    /// Create a header row which always stays visible and at the top.
    ///
    /// `height` is an inner height, like the row heights of the body (see [`TableBuilder`]):
    /// it excludes [`egui::style::TableStyle::cell_margin`].
    ///
    /// The header line ([`egui::style::TableStyle::header_stroke`]) is between the header
    /// and the body.
    pub fn header(self, height: f32, add_header_row: impl FnOnce(TableRow<'_, '_>)) -> Table<'a> {
        let Self {
            ui: parent,
            id_salt,
            mut columns,
            striped,
            resizable,
            cell_layout,
            scroll_options,
            sense,
            cell_margin,
            edge_margin,
        } = self;

        let (mut table_ui, inset, outside) = new_table_ui(parent, cell_margin, edge_margin);
        let ui = &mut table_ui;
        let available_width = available_width(ui, &scroll_options);

        let striped = striped.unwrap_or_else(|| ui.visuals().table_striped());
        resolve_resizable(&mut columns, resizable);

        let state_id = ui.scope_id().with(id_salt);

        auto_size_double_clicked_columns(ui, state_id, &mut columns);

        let (is_sizing_pass, state) = TableState::load(ui, state_id, &columns, available_width);

        let mut max_used_widths = vec![0.0; columns.len()];
        let line_widths = column_line_widths(ui, &columns);
        let table_top = ui.cursor().top();

        let mut ui_builder = egui::UiBuilder::new().scope_id(state_id.with("__header"));
        if is_sizing_pass {
            ui_builder = ui_builder.sizing_pass();
        }
        // Tables ignore `item_spacing`: the only gap between the header and the body
        // is that of the header line.
        let item_spacing = core::mem::take(&mut ui.spacing_mut().item_spacing);
        ui.scope_builder(ui_builder, |ui| {
            ui.spacing_mut().item_spacing = item_spacing; // for the cell contents
            let mut layout = StripLayout::new_table_row(ui, cell_layout, sense, outside);
            let mut response: Option<Response> = None;
            add_header_row(TableRow {
                layout: &mut layout,
                columns: &columns,
                line_widths: &line_widths,
                widths: &state.column_widths,
                max_used_widths: &mut max_used_widths,
                row_index: 0,
                col_index: 0,
                position: TableRowPosition {
                    header: true,
                    top: true,
                    bottom: false,
                },
                height,
                striped: false,
                hovered: false,
                selected: false,
                overline: false,
                response: &mut response,
            });
            layout.add_row_line(layout.ui.visuals().table.header_stroke);
            layout.allocate_rect();
        });
        ui.spacing_mut().item_spacing = item_spacing;

        Table {
            parent,
            ui: table_ui,
            inset,
            outside,
            has_header: true,
            table_top,
            state_id,
            columns,
            line_widths,
            available_width,
            state,
            max_used_widths,
            is_sizing_pass,
            striped,
            cell_layout,
            scroll_options,
            sense,
        }
    }

    /// Create table body without a header row
    pub fn body<F>(self, add_body_contents: F) -> ScrollAreaOutput<()>
    where
        F: for<'b> FnOnce(TableBody<'b>),
    {
        let Self {
            ui: parent,
            id_salt,
            mut columns,
            striped,
            resizable,
            cell_layout,
            scroll_options,
            sense,
            cell_margin,
            edge_margin,
        } = self;

        let (mut table_ui, inset, outside) = new_table_ui(parent, cell_margin, edge_margin);
        let ui = &mut table_ui;
        let available_width = available_width(ui, &scroll_options);

        let striped = striped.unwrap_or_else(|| ui.visuals().table_striped());
        resolve_resizable(&mut columns, resizable);

        let state_id = ui.scope_id().with(id_salt);

        auto_size_double_clicked_columns(ui, state_id, &mut columns);

        let (is_sizing_pass, state) = TableState::load(ui, state_id, &columns, available_width);

        let max_used_widths = vec![0.0; columns.len()];
        let line_widths = column_line_widths(ui, &columns);
        let table_top = ui.cursor().top();

        Table {
            parent,
            ui: table_ui,
            inset,
            outside,
            has_header: false,
            table_top,
            state_id,
            columns,
            line_widths,
            available_width,
            state,
            max_used_widths,
            is_sizing_pass,
            striped,
            cell_layout,
            scroll_options,
            sense,
        }
        .body(add_body_contents)
    }
}

/// The [`Ui`] to lay out a table in.
///
/// It is inset to make room for [`egui::style::TableStyle::outer_stroke`] outside the cells.
///
/// It has the same [`Ui::scope_id`] as `parent`, because the table state id is derived from it:
/// [`TableBuilder::reset`] computes that id from `parent`, so it must be the same.
fn new_table_ui(
    parent: &mut Ui,
    cell_margin: Option<Margin>,
    edge_margin: Vec2b,
) -> (Ui, Vec2, Margin) {
    let table_style = parent.visuals().table;
    let inset = Vec2::splat(table_style.outer_stroke.width);
    let cell_margin = cell_margin.unwrap_or(table_style.cell_margin);
    let outside = cell_margin.gate_xy(!edge_margin);
    let mut table_ui = parent.new_child(
        egui::UiBuilder::new()
            .scope_id(parent.scope_id())
            .max_rect(parent.available_rect_before_wrap().shrink2(inset) + outside)
            .layout(*parent.layout()),
    );
    // Everything in the table reads the margin from the style of its `Ui`:
    table_ui.visuals_mut().table.cell_margin = cell_margin;
    (table_ui, inset, outside)
}

/// Paint [`egui::style::TableStyle::outer_stroke`] around the table.
///
/// Painted after the body, so that the body fills do not cover it.
fn paint_table_outline(ui: &Ui, table_rect: Rect) {
    let table_style = &ui.visuals().table;

    // Outside the table, so that the lines between the cells stop at the outline:
    ui.painter().rect_stroke(
        table_rect.round_ui(),
        table_style.corner_radius,
        table_style.outer_stroke,
        egui::StrokeKind::Outside,
    );
}

/// The inner widths of the columns.
fn column_widths(
    ui: &Ui,
    sizing: &crate::sizing::Sizing,
    columns: &[Column],
    available_width: f32,
) -> Vec<f32> {
    let margin_x = ui.visuals().table.cell_margin.sum().x;
    let line_widths: f32 = column_line_widths(ui, columns).iter().sum();
    sizing.to_lengths(
        available_width - margin_x * columns.len() as f32 - line_widths,
        0.0,
    )
}

/// The width of the line between each column and the column on its left.
///
/// This is the gap between the outer rects of their cells.
/// It is zero for the first column, which has no column on its left.
/// After a resizable column, the resize line takes the place of the column line.
fn column_line_widths(ui: &Ui, columns: &[Column]) -> Vec<f32> {
    let column_line_width = ui.visuals().table.column_stroke.width;
    let resize_line_width = ui.visuals().table_resize_stroke().width;
    (0..columns.len())
        .map(|i| {
            if i == 0 {
                0.0
            } else if columns[i - 1].resizable == Some(true) {
                resize_line_width
            } else {
                column_line_width
            }
        })
        .collect()
}

/// The width available to the columns.
fn available_width(ui: &Ui, scroll_options: &TableScrollOptions) -> f32 {
    ui.available_rect_before_wrap().width()
        - (scroll_options.vscroll as i32 as f32) * ui.spacing().scroll.allocated_width()
}

/// Replace [`Column::resizable`] `None` with the table-wide default.
fn resolve_resizable(columns: &mut [Column], resizable: bool) {
    for column in columns {
        column.resizable = Some(column.resizable.unwrap_or(resizable));
    }
}

// ----------------------------------------------------------------------------

#[derive(Clone, Debug)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
struct TableState {
    column_widths: Vec<f32>,

    /// If known from previous frame
    #[cfg_attr(feature = "serde", serde(skip))]
    max_used_widths: Vec<f32>,
}

impl TableState {
    /// Return true if we should do a sizing pass.
    fn load(ui: &Ui, state_id: egui::Id, columns: &[Column], available_width: f32) -> (bool, Self) {
        let rect = Rect::from_min_size(ui.available_rect_before_wrap().min, Vec2::ZERO);
        ui.ctx().check_for_id_clash(state_id, rect, "Table");

        #[cfg(feature = "serde")]
        let state = ui.data_mut(|d| d.get_persisted::<Self>(state_id));
        #[cfg(not(feature = "serde"))]
        let state = ui.data_mut(|d| d.get_temp::<Self>(state_id));

        // Make sure that the stored widths aren't out-dated:
        let state = state.filter(|state| state.column_widths.len() == columns.len());

        let is_sizing_pass =
            ui.is_sizing_pass() || state.is_none() && columns.iter().any(|c| c.is_auto());

        let mut state = state.unwrap_or_else(|| {
            let initial_widths = column_widths(ui, &to_sizing(columns), columns, available_width);
            Self {
                column_widths: initial_widths,
                max_used_widths: Default::default(),
            }
        });

        if state.max_used_widths.len() == columns.len() {
            // Make sure any non-resizable `remainder` columns are updated
            // to take up the remainder of the current available width.
            // Also handles changing cell margins and line widths,
            // and the narrower available width of a sizing pass.
            let mut sizing = crate::sizing::Sizing::default();
            for (prev_width, max_used, column) in
                itertools::izip!(&state.column_widths, &state.max_used_widths, columns)
            {
                use crate::Size;

                // `resolve_resizable` has set all of them:
                let column_resizable = column.resizable == Some(true);
                let size = if column_resizable {
                    // Resiable columns keep their width:
                    Size::exact(*prev_width)
                } else {
                    match column.initial_width {
                        InitialColumnSize::Absolute(width) => Size::exact(width),
                        InitialColumnSize::Automatic(_) => Size::exact(*prev_width),
                        InitialColumnSize::Remainder => Size::remainder(),
                    }
                    .at_least(if column.clip || is_sizing_pass {
                        column.width_range.min
                    } else {
                        column.width_range.min.max(*max_used)
                    })
                    .at_most(column.width_range.max)
                };
                sizing.add(size);
            }
            state.column_widths = column_widths(ui, &sizing, columns, available_width);
        }

        (is_sizing_pass, state)
    }

    fn store(self, ui: &egui::Ui, state_id: egui::Id) {
        #[cfg(feature = "serde")]
        {
            ui.data_mut(|d| d.insert_persisted(state_id, self));
        }
        #[cfg(not(feature = "serde"))]
        {
            ui.data_mut(|d| d.insert_temp(state_id, self));
        }
    }

    fn reset(ui: &egui::Ui, state_id: egui::Id) {
        ui.data_mut(|d| d.remove::<Self>(state_id));
    }
}

// ----------------------------------------------------------------------------

/// Table struct which can construct a [`TableBody`].
///
/// Is created by [`TableBuilder`] by either calling [`TableBuilder::body`] or after creating a header row with [`TableBuilder::header`].
pub struct Table<'a> {
    parent: &'a mut Ui,

    /// Inside [`Self::parent`], inset by [`Self::inset`].
    ui: Ui,

    /// Room for [`egui::style::TableStyle::outer_stroke`] on each side.
    inset: Vec2,

    /// The outer margins of the edge cells that stick out of the table,
    /// from [`TableBuilder::edge_margin`].
    outside: Margin,

    has_header: bool,

    table_top: f32,
    state_id: egui::Id,
    columns: Vec<Column>,

    /// From [`column_line_widths`].
    line_widths: Vec<f32>,

    available_width: f32,
    state: TableState,

    /// Accumulated maximum used widths for each column.
    max_used_widths: Vec<f32>,

    /// During the sizing pass we calculate the width of columns with [`Column::auto`].
    is_sizing_pass: bool,
    striped: bool,
    cell_layout: egui::Layout,

    scroll_options: TableScrollOptions,

    sense: egui::Sense,
}

impl Table<'_> {
    /// Access the contained [`egui::Ui`].
    ///
    /// You can use this to e.g. modify the [`egui::Style`] with [`egui::Ui::style_mut`].
    pub fn ui_mut(&mut self) -> &mut egui::Ui {
        &mut self.ui
    }

    /// Create table body after adding a header row
    pub fn body<F>(self, add_body_contents: F) -> ScrollAreaOutput<()>
    where
        F: for<'b> FnOnce(TableBody<'b>),
    {
        let Table {
            parent,
            ui: mut table_ui,
            inset,
            table_top,
            state_id,
            columns,
            line_widths,
            mut available_width,
            mut state,
            mut max_used_widths,
            is_sizing_pass,
            striped,
            cell_layout,
            scroll_options,
            sense,
            outside,
            has_header,
        } = self;
        let ui = &mut table_ui;

        let TableScrollOptions {
            vscroll,
            drag_to_scroll,
            stick_to_bottom,
            scroll_to_row,
            scroll_offset_y,
            min_scrolled_height,
            max_scroll_height,
            auto_shrink,
            scroll_bar_visibility,
            animated,
        } = scroll_options;

        let cursor_position = ui.cursor().min;

        let mut scroll_area = ScrollArea::new([false, vscroll])
            .id_salt(state_id.with("__scroll_area"))
            .scroll_source(ScrollSource {
                drag: drag_to_scroll,
                ..Default::default()
            })
            .stick_to_bottom(stick_to_bottom)
            .min_scrolled_height(min_scrolled_height)
            .max_height(max_scroll_height)
            .auto_shrink(auto_shrink)
            .scroll_bar_visibility(scroll_bar_visibility)
            .animated(animated);

        if let Some(scroll_offset_y) = scroll_offset_y {
            scroll_area = scroll_area.vertical_scroll_offset(scroll_offset_y);
        }

        let columns_ref = &columns;
        let line_widths_ref = &line_widths;
        let widths_ref = &state.column_widths;
        let max_used_widths_ref = &mut max_used_widths;

        let scroll_area_out = scroll_area.show(ui, move |ui| {
            let mut scroll_to_y_range = None;

            let clip_rect = ui.clip_rect();

            let mut ui_builder = egui::UiBuilder::new().scope_id(self.state_id.with("__body"));
            if is_sizing_pass {
                ui_builder = ui_builder.sizing_pass();
            }
            ui.scope_builder(ui_builder, |ui| {
                let hovered_row_index_id = self.state_id.with("__table_hovered_row");
                let hovered_row_index =
                    ui.data_mut(|data| data.remove_temp::<usize>(hovered_row_index_id));

                let layout = StripLayout::new_table_row(ui, cell_layout, sense, outside);

                add_body_contents(TableBody {
                    layout,
                    has_header,
                    columns: columns_ref,
                    line_widths: line_widths_ref,
                    widths: widths_ref,
                    max_used_widths: max_used_widths_ref,
                    striped,
                    row_index: 0,
                    y_range: clip_rect.y_range(),
                    scroll_to_row: scroll_to_row.map(|(r, _)| r),
                    scroll_to_y_range: &mut scroll_to_y_range,
                    hovered_row_index,
                    hovered_row_index_id,
                });

                if scroll_to_row.is_some() && scroll_to_y_range.is_none() {
                    // TableBody::row didn't find the correct row, so scroll to the bottom:
                    scroll_to_y_range = Some(Rangef::new(f32::INFINITY, f32::INFINITY));
                }
            });

            if let Some(y_range) = scroll_to_y_range {
                let x = 0.0; // ignored, we only have vertical scrolling
                let rect = egui::Rect::from_x_y_ranges(x..=x, y_range);
                let align = scroll_to_row.and_then(|(_, a)| a);
                ui.scroll_to_rect(rect, align);
            }
        });

        let bottom = ui.min_rect().bottom();

        // The column widths are inner widths: add the cell margins and the lines.
        let margin_x = ui.visuals().table.cell_margin.sum().x;

        let table_width = state.column_widths.iter().sum::<f32>()
            + margin_x * state.column_widths.len() as f32
            + line_widths.iter().sum::<f32>();
        let visible_body = scroll_area_out.inner_rect;
        let body_bottom = visible_body.top() - scroll_area_out.state.clamped_offset().y
            + scroll_area_out.content_size.y;
        let table_rect = Rect::from_x_y_ranges(
            cursor_position.x..=cursor_position.x + table_width,
            table_top..=body_bottom.at_most(visible_body.bottom()),
        );
        // Around the space the table takes up, inside the margins that stick out:
        paint_table_outline(ui, table_rect - outside);

        let mut x = cursor_position.x;
        for (i, column_width) in state.column_widths.iter_mut().enumerate() {
            let column = &columns[i];
            let column_is_resizable = column.resizable == Some(true);
            let width_range = column.width_range;

            let is_last_column = i + 1 == columns.len();
            if is_last_column
                && column.initial_width == InitialColumnSize::Remainder
                && !ui.is_sizing_pass()
            {
                // If the last column is 'remainder', then let it fill the remainder!
                let eps = 0.1; // just to avoid some rounding errors.
                *column_width = available_width - line_widths[i] - margin_x - eps;
                if !column.clip {
                    *column_width = column_width.at_least(max_used_widths[i]);
                }
                *column_width = width_range.clamp(*column_width);
                break;
            }

            if ui.is_sizing_pass() {
                if column.clip {
                    // If we clip, we don't need to be as wide as the max used width
                    *column_width = column_width.min(max_used_widths[i]);
                } else {
                    *column_width = max_used_widths[i];
                }
            } else if !column.clip {
                // Unless we clip we don't want to shrink below the
                // size that was actually used:
                *column_width = column_width.at_least(max_used_widths[i]);
            }
            *column_width = width_range.clamp(*column_width);

            x += line_widths[i] + *column_width + margin_x;

            if column.is_auto() && (is_sizing_pass || !column_is_resizable) {
                *column_width = width_range.clamp(max_used_widths[i]);
            } else if column_is_resizable {
                let resize_id = column_resize_id(state_id, i);

                // In the middle of the gap between this column and the next:
                let line_x = x + 0.5 * line_widths.get(i + 1).copied().unwrap_or_default();
                let mut p0 = egui::pos2(line_x, table_top);
                let mut p1 = egui::pos2(line_x, bottom);
                let line_rect = egui::Rect::from_min_max(p0, p1)
                    .expand(ui.style().interaction.resize_grab_radius_side);

                let resize_response =
                    ui.interact(line_rect, resize_id, egui::Sense::click_and_drag());

                if column.auto_size_this_frame {
                    // Auto-size: resize to what is needed.
                    *column_width = width_range.clamp(max_used_widths[i]);
                } else if resize_response.dragged()
                    && let Some(pointer) = ui.ctx().pointer_latest_pos()
                {
                    let mut new_width = *column_width + pointer.x - line_x;
                    if !column.clip {
                        // Unless we clip we don't want to shrink below the
                        // size that was actually used.
                        // However, we still want to allow content that shrinks when you try
                        // to make the column less wide, so we allow some small shrinkage each frame:
                        // big enough to allow shrinking over time, small enough not to look ugly when
                        // shrinking fails. This is a bit of a HACK around immediate mode.
                        let max_shrinkage_per_frame = 8.0;
                        new_width =
                            new_width.at_least(max_used_widths[i] - max_shrinkage_per_frame);
                    }
                    new_width = width_range.clamp(new_width);

                    let line_x = line_x - *column_width + new_width;
                    (p0.x, p1.x) = (line_x, line_x);

                    *column_width = new_width;
                }

                let dragging_something_else =
                    ui.input(|i| i.pointer.any_down() || i.pointer.any_pressed());
                let resize_hover = resize_response.hovered() && !dragging_something_else;

                if resize_hover || resize_response.is_pointer_button_down_on() {
                    ui.set_cursor_icon(egui::CursorIcon::ResizeColumn);
                }

                let stroke = ui.resize_line_stroke(
                    resize_response.id,
                    egui::HighlightState::new(
                        resize_hover,
                        resize_response.is_pointer_button_down_on(),
                    ),
                    ui.visuals().table_resize_stroke(),
                );

                ui.painter().line_segment([p0, p1], stroke);
            }

            available_width -= line_widths[i] + *column_width + margin_x;
        }

        state.max_used_widths = max_used_widths;

        state.store(ui, state_id);

        // Make room for the outline in the parent:
        parent.advance_cursor_after_rect((table_ui.min_rect() - outside).expand2(inset));

        scroll_area_out
    }
}

/// The body of a table.
///
/// Is created by calling `body` on a [`Table`] (after adding a header row) or [`TableBuilder`] (without a header row).
pub struct TableBody<'a> {
    layout: StripLayout<'a>,

    has_header: bool,

    columns: &'a [Column],

    /// From [`column_line_widths`].
    line_widths: &'a [f32],

    /// Current column widths.
    widths: &'a [f32],

    /// Accumulated maximum used widths for each column.
    max_used_widths: &'a mut [f32],

    striped: bool,
    row_index: usize,
    y_range: Rangef,

    /// Look for this row to scroll to.
    scroll_to_row: Option<usize>,

    /// If we find the correct row to scroll to,
    /// this is set to the y-range of the row.
    scroll_to_y_range: &'a mut Option<Rangef>,

    hovered_row_index: Option<usize>,

    /// Used to store the hovered row index between frames.
    hovered_row_index_id: egui::Id,
}

impl<'a> TableBody<'a> {
    /// Access the contained [`egui::Ui`].
    ///
    /// You can use this to e.g. modify the [`egui::Style`] with [`egui::Ui::style_mut`].
    pub fn ui_mut(&mut self) -> &mut egui::Ui {
        self.layout.ui
    }

    /// Where in screen-space is the table body?
    pub fn max_rect(&self) -> Rect {
        self.layout
            .rect
            .translate(egui::vec2(0.0, self.scroll_offset_y()))
    }

    fn scroll_offset_y(&self) -> f32 {
        self.y_range.min - self.layout.rect.top()
    }

    /// Does the body row with this index get a stripe?
    ///
    /// The header counts as a row, so the first body row is striped if there is a header.
    fn is_striped(striped: bool, has_header: bool, body_row_index: usize) -> bool {
        striped && (usize::from(has_header) + body_row_index) % 2 == 1
    }

    /// Return a vector containing all column widths for this table body.
    ///
    /// These are inner widths, without the cell margins and the column lines
    /// (see [`TableBuilder`]).
    ///
    /// This is primarily meant for use with [`TableBody::heterogeneous_rows`] in cases where row
    /// heights are expected to according to the width of one or more cells -- for example, if text
    /// is wrapped rather than clipped within the cell.
    pub fn widths(&self) -> &[f32] {
        self.widths
    }

    /// Add a single row with the given height.
    ///
    /// `height` is an inner height: it excludes [`egui::style::TableStyle::cell_margin`]
    /// (see [`TableBuilder`]).
    ///
    /// There is a row line ([`egui::style::TableStyle::row_stroke`]) between
    /// every two adjacent rows of the body, however they were added.
    ///
    /// ⚠️ It is much more performant to use [`Self::rows`] or [`Self::heterogeneous_rows`],
    /// as those functions will only render the visible rows.
    pub fn row(&mut self, height: f32, add_row_content: impl FnOnce(TableRow<'a, '_>)) {
        if 0 < self.row_index {
            self.add_row_line();
        }
        let mut response: Option<Response> = None;
        let outer_top = self.layout.cursor.y;
        add_row_content(TableRow {
            layout: &mut self.layout,
            columns: self.columns,
            line_widths: self.line_widths,
            widths: self.widths,
            max_used_widths: self.max_used_widths,
            row_index: self.row_index,
            col_index: 0,
            position: TableRowPosition::body(self.has_header, self.row_index, false),
            height,
            striped: Self::is_striped(self.striped, self.has_header, self.row_index),
            hovered: self.hovered_row_index == Some(self.row_index),
            selected: false,
            overline: false,
            response: &mut response,
        });
        self.capture_hover_state(response.as_ref(), self.row_index);
        let bottom_y = self.layout.cursor.y;

        if Some(self.row_index) == self.scroll_to_row {
            *self.scroll_to_y_range = Some(Rangef::new(outer_top, bottom_y));
        }

        self.row_index += 1;
    }

    /// Add many rows with same height.
    ///
    /// Is a lot more performant than adding each individual row as non visible rows must not be rendered.
    ///
    /// `row_inner_height` is an inner height, like in [`Self::row`].
    ///
    /// If you need many rows with different heights, use [`Self::heterogeneous_rows`] instead.
    ///
    /// ### Example
    /// ```
    /// # egui::__run_test_ui(|ui| {
    /// use egui_extras::{TableBuilder, Column};
    /// TableBuilder::new(ui)
    ///     .column(Column::remainder().at_least(100.0))
    ///     .body(|mut body| {
    ///         let row_height = 18.0;
    ///         let num_rows = 10_000;
    ///         body.rows(row_height, num_rows, |mut row| {
    ///             let row_index = row.index();
    ///             row.col(|ui| {
    ///                 ui.label(format!("First column of row {row_index}"));
    ///             });
    ///         });
    ///     });
    /// # });
    /// ```
    pub fn rows(
        mut self,
        row_inner_height: f32,
        total_rows: usize,
        mut add_row_content: impl FnMut(TableRow<'_, '_>),
    ) {
        if total_rows == 0 {
            return;
        }
        if 0 < self.row_index {
            self.add_row_line();
        }

        let table_style = &self.layout.ui.visuals().table;
        let line_width = table_style.row_stroke.width;
        let row_outer_height = row_inner_height + table_style.cell_margin.sum().y;

        // The distance between the outer tops of two adjacent rows:
        let row_stride = row_outer_height + line_width;
        let total_height = total_rows as f32 * row_stride - line_width;

        if let Some(scroll_to_row) = self.scroll_to_row {
            let outer_top = scroll_to_row.at_most(total_rows - 1) as f32 * row_stride;
            *self.scroll_to_y_range = Some(Rangef::new(
                self.layout.cursor.y + outer_top,
                self.layout.cursor.y + outer_top + row_outer_height,
            ));
        }

        let scroll_offset_y = self.scroll_offset_y().min(total_height);
        let max_height = self.y_range.span();
        let mut min_row = 0;

        if scroll_offset_y > 0.0 {
            min_row = (scroll_offset_y / row_stride).floor() as usize;
            self.add_buffer(min_row as f32 * row_stride);
        }

        let max_row = ((scroll_offset_y + max_height) / row_stride).ceil() as usize + 1;
        let max_row = max_row.min(total_rows);

        for row_index in min_row..max_row {
            let mut response: Option<Response> = None;
            add_row_content(TableRow {
                layout: &mut self.layout,
                columns: self.columns,
                line_widths: self.line_widths,
                widths: self.widths,
                max_used_widths: self.max_used_widths,
                row_index,
                col_index: 0,
                position: TableRowPosition::body(
                    self.has_header,
                    row_index + self.row_index,
                    row_index + 1 == total_rows,
                ),
                height: row_inner_height,
                striped: Self::is_striped(
                    self.striped,
                    self.has_header,
                    row_index + self.row_index,
                ),
                hovered: self.hovered_row_index == Some(row_index),
                selected: false,
                overline: false,
                response: &mut response,
            });
            self.capture_hover_state(response.as_ref(), row_index);
            if row_index + 1 < total_rows {
                self.add_row_line();
            }
        }

        if max_row < total_rows {
            self.add_buffer((total_rows - max_row) as f32 * row_stride - line_width);
        }
    }

    /// Add rows with varying heights.
    ///
    /// This takes a very slight performance hit compared to [`TableBody::rows`] due to the need to
    /// iterate over all row heights in order to calculate the virtual table height above and below the
    /// visible region, but it is many orders of magnitude more performant than adding individual
    /// heterogeneously-sized rows using [`TableBody::row`] at the cost of the additional complexity
    /// that comes with pre-calculating row heights and representing them as an iterator.
    ///
    /// `heights` are inner heights, like in [`Self::row`].
    ///
    /// ### Example
    /// ```
    /// # egui::__run_test_ui(|ui| {
    /// use egui_extras::{TableBuilder, Column};
    /// TableBuilder::new(ui)
    ///     .column(Column::remainder().at_least(100.0))
    ///     .body(|mut body| {
    ///         let row_heights: Vec<f32> = vec![60.0, 18.0, 31.0, 240.0];
    ///         body.heterogeneous_rows(row_heights.into_iter(), |mut row| {
    ///             let row_index = row.index();
    ///             let thick = row_index % 6 == 0;
    ///             row.col(|ui| {
    ///                 ui.centered_and_justified(|ui| {
    ///                     ui.label(row_index.to_string());
    ///                 });
    ///             });
    ///         });
    ///     });
    /// # });
    /// ```
    pub fn heterogeneous_rows(
        mut self,
        heights: impl Iterator<Item = f32>,
        mut add_row_content: impl FnMut(TableRow<'_, '_>),
    ) {
        let mut enumerated_heights = heights.enumerate().peekable();
        if 0 < self.row_index && enumerated_heights.peek().is_some() {
            self.add_row_line();
        }

        let table_style = &self.layout.ui.visuals().table;
        let margin_y = table_style.cell_margin.sum().y;
        let line_width = table_style.row_stroke.width;

        // The outer y-range of each row in turn, relative to the top of the first row:
        let mut next_outer_top: f64 = 0.0;
        let mut next_outer_y_range = |row_inner_height: f32| {
            let outer_top = next_outer_top;
            let outer_bottom = outer_top + (row_inner_height + margin_y) as f64;
            next_outer_top = outer_bottom + line_width as f64;
            (outer_top, outer_bottom)
        };

        let max_height = self.y_range.span();
        let scroll_offset_y = self.scroll_offset_y() as f64;

        let scroll_to_y_range_offset = self.layout.cursor.y as f64;

        let mut outer_bottom: f64 = 0.0;

        // Skip the invisible rows, and populate the first non-virtual row.
        while let Some((row_index, row_height)) = enumerated_heights.next() {
            let outer_top;
            (outer_top, outer_bottom) = next_outer_y_range(row_height);

            if Some(row_index) == self.scroll_to_row {
                *self.scroll_to_y_range = Some(Rangef::new(
                    (scroll_to_y_range_offset + outer_top) as f32,
                    (scroll_to_y_range_offset + outer_bottom) as f32,
                ));
            }

            if scroll_offset_y <= outer_bottom {
                // This row is visible:
                self.add_buffer(outer_top as f32); // skip all the invisible rows
                let is_last_row = enumerated_heights.peek().is_none();
                let mut response: Option<Response> = None;
                add_row_content(TableRow {
                    layout: &mut self.layout,
                    columns: self.columns,
                    line_widths: self.line_widths,
                    widths: self.widths,
                    max_used_widths: self.max_used_widths,
                    row_index,
                    col_index: 0,
                    position: TableRowPosition::body(
                        self.has_header,
                        row_index + self.row_index,
                        is_last_row,
                    ),
                    height: row_height,
                    striped: Self::is_striped(
                        self.striped,
                        self.has_header,
                        row_index + self.row_index,
                    ),
                    hovered: self.hovered_row_index == Some(row_index),
                    selected: false,
                    overline: false,
                    response: &mut response,
                });
                self.capture_hover_state(response.as_ref(), row_index);
                if !is_last_row {
                    self.add_row_line();
                }
                break;
            }
        }

        // populate visible rows:
        while let Some((row_index, row_height)) = enumerated_heights.next() {
            let outer_top;
            (outer_top, outer_bottom) = next_outer_y_range(row_height);
            let is_last_row = enumerated_heights.peek().is_none();
            let mut response: Option<Response> = None;
            add_row_content(TableRow {
                layout: &mut self.layout,
                columns: self.columns,
                line_widths: self.line_widths,
                widths: self.widths,
                max_used_widths: self.max_used_widths,
                row_index,
                col_index: 0,
                position: TableRowPosition::body(
                    self.has_header,
                    row_index + self.row_index,
                    is_last_row,
                ),
                height: row_height,
                striped: Self::is_striped(
                    self.striped,
                    self.has_header,
                    row_index + self.row_index,
                ),
                hovered: self.hovered_row_index == Some(row_index),
                overline: false,
                selected: false,
                response: &mut response,
            });
            self.capture_hover_state(response.as_ref(), row_index);
            if !is_last_row {
                self.add_row_line();
            }

            if Some(row_index) == self.scroll_to_row {
                *self.scroll_to_y_range = Some(Rangef::new(
                    (scroll_to_y_range_offset + outer_top) as f32,
                    (scroll_to_y_range_offset + outer_bottom) as f32,
                ));
            }

            if outer_bottom > scroll_offset_y + max_height as f64 {
                break;
            }
        }

        // calculate height below the visible table range:
        let visible_bottom = outer_bottom;
        for (row_index, row_height) in enumerated_heights {
            let outer_top;
            (outer_top, outer_bottom) = next_outer_y_range(row_height);
            if Some(row_index) == self.scroll_to_row {
                *self.scroll_to_y_range = Some(Rangef::new(
                    (scroll_to_y_range_offset + outer_top) as f32,
                    (scroll_to_y_range_offset + outer_bottom) as f32,
                ));
            }
        }

        if self.scroll_to_row.is_some() && self.scroll_to_y_range.is_none() {
            // Catch desire to scroll past the end:
            *self.scroll_to_y_range = Some(Rangef::point(
                (scroll_to_y_range_offset + outer_bottom) as f32,
            ));
        }

        // The line below the last visible row is already there:
        let height_below_visible = outer_bottom - visible_bottom - line_width as f64;
        if height_below_visible > 0.0 {
            // we need to add a buffer to allow the table to
            // accurately calculate the scrollbar position
            self.add_buffer(height_below_visible as f32);
        }
    }

    /// Add the line between two rows of the body, in a gap of its own.
    fn add_row_line(&mut self) {
        let stroke = self.layout.ui.visuals().table.row_stroke;
        self.layout.add_row_line(stroke);
    }

    // Create a table row buffer of the given height to represent the non-visible portion of the
    // table.
    fn add_buffer(&mut self, height: f32) {
        self.layout.skip_space(egui::vec2(0.0, height));
    }

    // Capture the hover information for the just created row. This is used in the next render
    // to ensure that the entire row is highlighted.
    fn capture_hover_state(&self, response: Option<&Response>, row_index: usize) {
        let is_row_hovered = response.is_some_and(|r| r.hovered());
        if is_row_hovered {
            self.layout
                .ui
                .data_mut(|data| data.insert_temp(self.hovered_row_index_id, row_index));
        }
    }
}

impl Drop for TableBody<'_> {
    fn drop(&mut self) {
        self.layout.allocate_rect();
    }
}

/// The row of a table.
/// Is created by [`TableRow`] for each created [`TableBody::row`] or each visible row in rows created by calling [`TableBody::rows`].
pub struct TableRow<'a, 'b> {
    layout: &'b mut StripLayout<'a>,
    columns: &'b [Column],

    /// From [`column_line_widths`].
    line_widths: &'b [f32],

    widths: &'b [f32],

    /// grows during building with the maximum widths
    max_used_widths: &'b mut [f32],

    /// The index of the row in the body, starting at 0.
    ///
    /// Header rows have index 0 too.
    /// Use [`TableRowPosition::top`] to find the top row of the table.
    row_index: usize,
    col_index: usize,
    height: f32,

    position: TableRowPosition,

    striped: bool,
    hovered: bool,
    selected: bool,
    overline: bool,

    response: &'b mut Option<Response>,
}

impl TableRow<'_, '_> {
    /// Add the contents of a column on this row (i.e. a cell).
    ///
    /// Returns the used inner rect (`min_rect`) plus the [`Response`] of the whole cell.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn col(&mut self, add_cell_contents: impl FnOnce(&mut Ui)) -> (Rect, Response) {
        let col_index = self.col_index;

        let clip = self.columns.get(col_index).is_some_and(|c| c.clip);
        let auto_size_this_frame = self
            .columns
            .get(col_index)
            .is_some_and(|c| c.auto_size_this_frame);

        let width = if let Some(width) = self.widths.get(col_index) {
            self.col_index += 1;
            *width
        } else {
            crate::log_or_panic!(
                "Added more `Table` columns than were pre-allocated ({} pre-allocated)",
                self.widths.len()
            );
            8.0 // anything will look wrong, so pick something that is obviously wrong
        };

        let width = CellSize::Absolute(width);
        let height = CellSize::Absolute(self.height);

        let flags = StripLayoutFlags {
            clip,
            striped: self.striped,
            hovered: self.hovered,
            selected: self.selected,
            overline: self.overline,
            table_cell: Some(TableCellPosition {
                row: self.position,
                first_col: col_index == 0,
                last_col: col_index + 1 == self.columns.len(),
                gap_left: self.line_widths.get(col_index).copied().unwrap_or_default(),
                column_line_left: col_index
                    .checked_sub(1)
                    .and_then(|prev| self.columns.get(prev))
                    .is_some_and(|prev| prev.resizable != Some(true)),
            }),
            sizing_pass: auto_size_this_frame || self.layout.ui.is_sizing_pass(),
        };

        let (used_rect, response) = self.layout.add(
            flags,
            width,
            height,
            egui::IdSalt::new((self.row_index, col_index)),
            add_cell_contents,
        );

        if let Some(max_w) = self.max_used_widths.get_mut(col_index) {
            *max_w = max_w.max(used_rect.width());
        }

        *self.response = Some(
            self.response
                .as_ref()
                .map_or_else(|| response.clone(), |r| r.union(response.clone())),
        );

        (used_rect, response)
    }

    /// Set the selection highlight state for cells added after a call to this function.
    #[inline]
    pub fn set_selected(&mut self, selected: bool) {
        self.selected = selected;
    }

    /// Set the hovered highlight state for cells added after a call to this function.
    #[inline]
    pub fn set_hovered(&mut self, hovered: bool) {
        self.hovered = hovered;
    }

    /// Set the overline state for this row. The overline is a line above the row,
    /// usable for e.g. visually grouping rows.
    #[inline]
    pub fn set_overline(&mut self, overline: bool) {
        self.overline = overline;
    }

    /// Returns a union of the [`Response`]s of the cells added to the row up to this point.
    ///
    /// You need to add at least one row to the table before calling this function.
    pub fn response(&self) -> Response {
        self.response
            .clone()
            .expect("Should only be called after `col`")
    }

    /// Returns the index of the row.
    #[inline]
    pub fn index(&self) -> usize {
        self.row_index
    }

    /// Returns the index of the column. Incremented after a column is added.
    #[inline]
    pub fn col_index(&self) -> usize {
        self.col_index
    }
}

impl Drop for TableRow<'_, '_> {
    #[inline]
    fn drop(&mut self) {
        self.layout.end_line();
    }
}
