use alloc::sync::Arc;

use emath::TSTransform;

use crate::{
    Context, CursorIcon, Event, Galley, Id, LayerId, Plugin, Pos2, Rect, Response, Ui,
    ViewportIdMap, layers::ShapeIdx, text::CCursor, text_selection::CCursorRange,
};

use super::{
    TextCursorState,
    text_cursor_state::{
        GranularDragSelect, SelectGranularity, cursor_rect, extend_granular_select, select_unit_at,
    },
    visuals::{RowVertexIndices, paint_text_selection},
};

/// Turn on to help debug this
const DEBUG: bool = false; // Don't merge `true`!

/// One end of a text selection, inside any widget.
#[derive(Clone, Copy)]
struct WidgetTextCursor {
    widget_id: Id,
    ccursor: CCursor,

    /// Last known screen position
    pos: Pos2,
}

impl WidgetTextCursor {
    fn new(
        widget_id: Id,
        cursor: impl Into<CCursor>,
        global_from_galley: TSTransform,
        galley: &Galley,
    ) -> Self {
        let ccursor = cursor.into();
        let pos = global_from_galley * pos_in_galley(galley, ccursor);
        Self {
            widget_id,
            ccursor,
            pos,
        }
    }
}

fn pos_in_galley(galley: &Galley, ccursor: CCursor) -> Pos2 {
    galley.pos_from_cursor(ccursor).center()
}

impl core::fmt::Debug for WidgetTextCursor {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        let Self {
            widget_id,
            ccursor,
            pos: _,
        } = self;
        f.debug_struct("WidgetTextCursor")
            .field("widget_id", &widget_id.short_debug_format())
            .field("ccursor", &ccursor.index)
            .finish_non_exhaustive()
    }
}

/// A label selection that started with a double- or triple-click,
/// remembered so that dragging and shift-clicking extend it by whole words or lines,
/// while keeping the originally clicked word or line selected.
///
/// Both ends of the anchor word/line are always in the same widget,
/// but the drag may extend the selection into other widgets.
#[derive(Clone, Copy, Debug)]
struct GranularDrag {
    /// The unit of the current gesture (e.g. a shift-click extends by characters).
    granularity: SelectGranularity,

    /// Start of the word/line that was initially clicked.
    anchor_min: WidgetTextCursor,

    /// End of the word/line that was initially clicked.
    anchor_max: WidgetTextCursor,
}

#[derive(Clone, Copy, Debug)]
struct CurrentSelection {
    /// The selection is in this layer.
    ///
    /// This is to constrain a selection to a single Window.
    pub layer_id: LayerId,

    /// When selecting with a mouse, this is where the mouse was released.
    /// When moving with e.g. shift+arrows, this is what moves.
    /// Note that the two ends can come in any order, and also be equal (no selection).
    pub primary: WidgetTextCursor,

    /// When selecting with a mouse, this is where the mouse was first pressed.
    /// This part of the cursor does not move when shift is down.
    pub secondary: WidgetTextCursor,
}

/// Handles text selection in labels (NOT in [`crate::TextEdit`])s.
///
/// Each viewport has its own state, because viewports are rendered in separate passes.
#[derive(Clone, Debug, Default)]
pub struct LabelSelectionState {
    states: ViewportIdMap<ViewportLabelSelectionState>,
}

/// Text selection state for all labels in one viewport.
#[derive(Clone, Debug)]
struct ViewportLabelSelectionState {
    /// The current selection, if any.
    selection: Option<CurrentSelection>,

    selection_bbox_last_frame: Rect,
    selection_bbox_this_frame: Rect,

    /// Any label hovered this frame?
    any_hovered: bool,

    /// Are we in drag-to-select state?
    is_dragging: bool,

    /// Set if the current selection started with a double- or triple-click,
    /// so that dragging extends the selection by whole words or lines.
    granular_drag: Option<GranularDrag>,

    /// Have we reached the widget containing the primary selection?
    has_reached_primary: bool,

    /// Have we reached the widget containing the secondary selection?
    has_reached_secondary: bool,

    /// Accumulated text to copy.
    text_to_copy: String,
    last_copied_galley_rect: Option<Rect>,

    /// Has the selection changed since it was last reported with [`crate::OutputCommand::TextSelectionSettled`]?
    selection_is_dirty: bool,

    /// Should we report the selection with [`crate::OutputCommand::TextSelectionSettled`] at the end of this pass?
    report_selection: bool,

    /// Painted selections this frame.
    ///
    /// Kept so we can undo a bad selection visualization if we don't see both ends of the selection this frame.
    painted_selections: Vec<(ShapeIdx, Vec<RowVertexIndices>)>,
}

impl Default for ViewportLabelSelectionState {
    fn default() -> Self {
        Self {
            selection: Default::default(),
            selection_bbox_last_frame: Rect::NOTHING,
            selection_bbox_this_frame: Rect::NOTHING,
            any_hovered: Default::default(),
            is_dragging: Default::default(),
            granular_drag: Default::default(),
            has_reached_primary: Default::default(),
            has_reached_secondary: Default::default(),
            text_to_copy: Default::default(),
            last_copied_galley_rect: Default::default(),
            selection_is_dirty: Default::default(),
            report_selection: Default::default(),
            painted_selections: Default::default(),
        }
    }
}

impl Plugin for LabelSelectionState {
    fn debug_name(&self) -> &'static str {
        "LabelSelectionState"
    }

    fn on_begin_pass(&mut self, ui: &mut Ui) {
        self.states
            .entry(ui.ctx().viewport_id())
            .or_default()
            .on_begin_pass(ui);
    }

    fn on_end_pass(&mut self, ui: &mut Ui) {
        let viewport_id = ui.ctx().viewport_id();
        let state = self.states.entry(viewport_id).or_default();
        state.on_end_pass(ui);
        if !state.is_active() {
            self.states.remove(&viewport_id);
        }
    }
}

impl LabelSelectionState {
    /// Is there a label text selection in any viewport?
    pub fn has_selection(&self) -> bool {
        self.states
            .values()
            .any(ViewportLabelSelectionState::has_selection)
    }

    /// Clear all label text selections in all viewports.
    pub fn clear_selection(&mut self) {
        self.states.clear();
    }

    /// Handle text selection state for a label or similar widget.
    /// This also takes care of painting the galley.
    pub fn label_text_selection(
        ui: &Ui,
        response: &Response,
        galley_pos: Pos2,
        mut galley: Arc<Galley>,
        fallback_color: epaint::Color32,
        underline: epaint::Stroke,
    ) {
        let plugin = ui.ctx().plugin::<Self>();
        let mut plugin = plugin.lock();
        let state = plugin.states.entry(ui.ctx().viewport_id()).or_default();
        let new_vertex_indices = state.on_label(ui, response, galley_pos, &mut galley);

        let shape_idx = ui.painter().add(
            epaint::TextShape::new(galley_pos, galley, fallback_color).with_underline(underline),
        );

        if !new_vertex_indices.is_empty() {
            state
                .painted_selections
                .push((shape_idx, new_vertex_indices));
        }
    }
}

impl ViewportLabelSelectionState {
    fn on_begin_pass(&mut self, ui: &Ui) {
        if ui.input(|i| i.pointer.any_pressed() && !i.modifiers.shift) {
            // Maybe a new selection is about to begin, but the old one is over:
            // state.selection = None; // TODO(emilk): this makes sense, but doesn't work as expected.
        }

        if ui.input(|i| i.pointer.any_pressed()) {
            if ui.input(|i| i.modifiers.shift) && self.selection.is_some() {
                // A shift-click extends the current selection, keeping any double- or
                // triple-clicked word/line selected, but now by the granularity of this press:
                if let Some(granular) = &mut self.granular_drag {
                    granular.granularity = SelectGranularity::of_press(ui);
                }
            } else {
                // Any other new press ends the previous word/line selection.
                // If this press is a double- or triple-click on a label,
                // `on_label` will set this again later this pass:
                self.granular_drag = None;
            }
        }

        self.selection_bbox_last_frame = self.selection_bbox_this_frame;
        self.selection_bbox_this_frame = Rect::NOTHING;

        self.any_hovered = false;
        self.has_reached_primary = false;
        self.has_reached_secondary = false;
        self.text_to_copy.clear();
        self.last_copied_galley_rect = None;
        self.painted_selections.clear();
        self.report_selection = self.selection_is_dirty && !ui.input(|i| i.pointer.any_down());
    }

    fn on_end_pass(&mut self, ui: &Ui) {
        if self.is_dragging {
            ui.set_cursor_icon(CursorIcon::Text);
        }

        if !self.has_reached_primary || !self.has_reached_secondary {
            // We didn't see both cursors this frame,
            // maybe because they are outside the visible area (scrolling),
            // or one disappeared. In either case we will have horrible glitches, so let's just deselect.

            let prev_selection = self.selection.take();
            if let Some(selection) = prev_selection {
                // This was the first frame of glitch, so hide the
                // glitching by removing all painted selections:
                ui.graphics_mut(|layers| {
                    if let Some(list) = layers.get_mut(selection.layer_id) {
                        for (shape_idx, row_selections) in self.painted_selections.drain(..) {
                            list.mutate_shape(shape_idx, |shape| {
                                if let epaint::Shape::Text(text_shape) = &mut shape.shape {
                                    let galley = Arc::make_mut(&mut text_shape.galley);
                                    for row_selection in row_selections {
                                        if let Some(placed_row) =
                                            galley.rows.get_mut(row_selection.row)
                                        {
                                            let row = Arc::make_mut(&mut placed_row.row);
                                            for vertex_index in row_selection.vertex_indices {
                                                if let Some(vertex) = row
                                                    .visuals
                                                    .mesh
                                                    .vertices
                                                    .get_mut(vertex_index as usize)
                                                {
                                                    vertex.color = epaint::Color32::TRANSPARENT;
                                                }
                                            }
                                        }
                                    }
                                }
                            });
                        }
                    }
                });
            }
        }

        let pressed_escape = ui.input(|i| i.key_pressed(crate::Key::Escape));
        let clicked_something_else = ui.input(|i| i.pointer.any_pressed()) && !self.any_hovered;
        let delected_everything = pressed_escape || clicked_something_else;

        if delected_everything {
            self.selection = None;
        }

        if ui.input(|i| i.pointer.any_released()) {
            self.is_dragging = false;
        }

        let text_to_copy = core::mem::take(&mut self.text_to_copy);
        if self.report_selection {
            self.selection_is_dirty = false;
            if !text_to_copy.is_empty() {
                ui.ctx()
                    .send_cmd(crate::OutputCommand::TextSelectionSettled(
                        text_to_copy.clone(),
                    ));
            }
        }
        if !text_to_copy.is_empty() && got_copy_event(ui.ctx()) {
            ui.copy_text(text_to_copy);
        }
    }

    fn is_active(&self) -> bool {
        self.selection.is_some() || self.is_dragging
    }

    fn has_selection(&self) -> bool {
        self.selection.is_some()
    }

    fn copy_text(&mut self, new_galley_rect: Rect, galley: &Galley, cursor_range: &CCursorRange) {
        let new_text = selected_text(galley, cursor_range);
        if new_text.is_empty() {
            return;
        }

        if self.text_to_copy.is_empty() {
            self.text_to_copy = new_text;
            self.last_copied_galley_rect = Some(new_galley_rect);
            return;
        }

        let Some(last_copied_galley_rect) = self.last_copied_galley_rect else {
            self.text_to_copy = new_text;
            self.last_copied_galley_rect = Some(new_galley_rect);
            return;
        };

        // We need to append or prepend the new text to the already copied text.
        // We need to do so intelligently.

        if last_copied_galley_rect.bottom() <= new_galley_rect.top() {
            self.text_to_copy.push('\n');
            let vertical_distance = new_galley_rect.top() - last_copied_galley_rect.bottom();
            if estimate_row_height(galley) * 0.5 < vertical_distance {
                self.text_to_copy.push('\n');
            }
        } else {
            let existing_ends_with_space =
                self.text_to_copy.chars().last().map(|c| c.is_whitespace());

            let new_text_starts_with_space_or_punctuation = new_text
                .chars()
                .next()
                .is_some_and(|c| c.is_whitespace() || c.is_ascii_punctuation());

            if existing_ends_with_space == Some(false) && !new_text_starts_with_space_or_punctuation
            {
                self.text_to_copy.push(' ');
            }
        }

        self.text_to_copy.push_str(&new_text);
        self.last_copied_galley_rect = Some(new_galley_rect);
    }

    fn cursor_for(
        &mut self,
        ui: &Ui,
        response: &Response,
        global_from_galley: TSTransform,
        galley: &Galley,
    ) -> TextCursorState {
        let Some(selection) = &mut self.selection else {
            // Nothing selected.
            return TextCursorState::default();
        };

        if selection.layer_id != response.layer_id {
            // Selection is in another layer
            return TextCursorState::default();
        }

        let galley_from_global = global_from_galley.inverse();

        let multi_widget_text_select = ui.style().interaction.multi_widget_text_select;

        let may_select_widget =
            multi_widget_text_select || selection.primary.widget_id == response.id;

        if self.is_dragging
            && may_select_widget
            && let Some(pointer_pos) = ui.ctx().pointer_interact_pos()
        {
            let galley_rect = global_from_galley * Rect::from_min_size(Pos2::ZERO, galley.size());
            let galley_rect = galley_rect.intersect(ui.clip_rect());

            let is_in_same_column = galley_rect
                .x_range()
                .intersects(self.selection_bbox_last_frame.x_range());

            let has_reached_primary =
                self.has_reached_primary || response.id == selection.primary.widget_id;
            let has_reached_secondary =
                self.has_reached_secondary || response.id == selection.secondary.widget_id;

            let new_primary = if response.contains_pointer() {
                // Dragging into this widget - easy case:
                let cursor_at_pointer =
                    galley.cursor_from_pos((galley_from_global * pointer_pos).to_vec2());

                if let Some(granular) = &self.granular_drag {
                    // The selection started with a double- or triple-click,
                    // so extend it by whole words or lines:
                    if response.id == granular.anchor_min.widget_id {
                        // We are in the same widget as the anchor word/line:
                        let anchor = CCursorRange::two(
                            granular.anchor_min.ccursor,
                            granular.anchor_max.ccursor,
                        );
                        let range = extend_granular_select(
                            granular.granularity,
                            anchor,
                            galley.text(),
                            cursor_at_pointer,
                        );
                        selection.secondary = WidgetTextCursor::new(
                            response.id,
                            range.secondary,
                            global_from_galley,
                            galley,
                        );
                        Some(range.primary)
                    } else {
                        // The drag has left the anchor's widget.
                        // Are we before or after the anchor? Decide by screen position:
                        let after_anchor = granular.anchor_max.pos.y < pointer_pos.y
                            || (granular.anchor_min.pos.y <= pointer_pos.y
                                && granular.anchor_max.pos.x <= pointer_pos.x);

                        let unit =
                            select_unit_at(granular.granularity, galley.text(), cursor_at_pointer);
                        let [unit_min, unit_max] = unit.sorted_cursors();

                        if after_anchor {
                            selection.secondary = granular.anchor_min;
                            Some(unit_max)
                        } else {
                            selection.secondary = granular.anchor_max;
                            Some(unit_min)
                        }
                    }
                } else {
                    Some(cursor_at_pointer)
                }
            } else if is_in_same_column
                && !self.has_reached_primary
                && selection.primary.pos.y <= selection.secondary.pos.y
                && pointer_pos.y <= galley_rect.top()
                && galley_rect.top() <= selection.secondary.pos.y
            {
                // The user is dragging the text selection upwards, above the first selected widget (this one):
                if DEBUG {
                    ui.ctx()
                        .debug_text(format!("Upwards drag; include {:?}", response.id));
                }
                Some(galley.begin())
            } else if is_in_same_column
                && has_reached_secondary
                && has_reached_primary
                && selection.secondary.pos.y <= selection.primary.pos.y
                && selection.secondary.pos.y <= galley_rect.bottom()
                && galley_rect.bottom() <= pointer_pos.y
            {
                // The user is dragging the text selection downwards, below this widget.
                // We move the cursor to the end of this widget,
                // (and we may do the same for the next widget too).
                if DEBUG {
                    ui.ctx()
                        .debug_text(format!("Downwards drag; include {:?}", response.id));
                }
                Some(galley.end())
            } else {
                None
            };

            if let Some(new_primary) = new_primary {
                selection.primary =
                    WidgetTextCursor::new(response.id, new_primary, global_from_galley, galley);

                // We don't want the latency of `drag_started`.
                let drag_started = ui.input(|i| i.pointer.any_pressed());
                if drag_started {
                    if selection.layer_id == response.layer_id {
                        if ui.input(|i| i.modifiers.shift) {
                            // A continuation of a previous selection.
                        } else {
                            // A new selection in the same layer.
                            selection.secondary = selection.primary;
                        }
                    } else {
                        // A new selection in a new layer.
                        selection.layer_id = response.layer_id;
                        selection.secondary = selection.primary;
                    }
                }
            }
        }

        let has_primary = response.id == selection.primary.widget_id;
        let has_secondary = response.id == selection.secondary.widget_id;

        if has_primary {
            selection.primary.pos =
                global_from_galley * pos_in_galley(galley, selection.primary.ccursor);
        }
        if has_secondary {
            selection.secondary.pos =
                global_from_galley * pos_in_galley(galley, selection.secondary.ccursor);
        }

        self.has_reached_primary |= has_primary;
        self.has_reached_secondary |= has_secondary;

        let primary = has_primary.then_some(selection.primary.ccursor);
        let secondary = has_secondary.then_some(selection.secondary.ccursor);

        // The following code assumes we will encounter both ends of the cursor
        // at some point (but in any order).
        // If we don't (e.g. because one endpoint is outside the visible scroll areas),
        // we will have annoying failure cases.

        match (primary, secondary) {
            (Some(primary), Some(secondary)) => {
                // This is the only selected label.
                TextCursorState::from(CCursorRange {
                    primary,
                    secondary,
                    h_pos: None,
                })
            }

            (Some(primary), None) => {
                // This labels contains only the primary cursor.
                let secondary = if self.has_reached_secondary {
                    // Secondary was before primary.
                    // Select everything up to the cursor.
                    // We assume normal left-to-right and top-down layout order here.
                    galley.begin()
                } else {
                    // Select everything from the cursor onward:
                    galley.end()
                };
                TextCursorState::from(CCursorRange {
                    primary,
                    secondary,
                    h_pos: None,
                })
            }

            (None, Some(secondary)) => {
                // This labels contains only the secondary cursor
                let primary = if self.has_reached_primary {
                    // Primary was before secondary.
                    // Select everything up to the cursor.
                    // We assume normal left-to-right and top-down layout order here.
                    galley.begin()
                } else {
                    // Select everything from the cursor onward:
                    galley.end()
                };
                TextCursorState::from(CCursorRange {
                    primary,
                    secondary,
                    h_pos: None,
                })
            }

            (None, None) => {
                // This widget has neither the primary or secondary cursor.
                let is_in_middle = self.has_reached_primary != self.has_reached_secondary;
                if is_in_middle {
                    if DEBUG {
                        response.ctx.debug_text(format!(
                            "widget in middle: {:?}, between {:?} and {:?}",
                            response.id, selection.primary.widget_id, selection.secondary.widget_id,
                        ));
                    }
                    // …but it is between the two selection endpoints, and so is fully selected.
                    TextCursorState::from(CCursorRange::two(galley.begin(), galley.end()))
                } else {
                    // Outside the selected range
                    TextCursorState::default()
                }
            }
        }
    }

    /// Returns the painted selections, if any.
    fn on_label(
        &mut self,
        ui: &Ui,
        response: &Response,
        galley_pos_in_layer: Pos2,
        galley: &mut Arc<Galley>,
    ) -> Vec<RowVertexIndices> {
        let widget_id = response.id;

        let global_from_layer = ui
            .ctx()
            .layer_transform_to_global(ui.layer_id())
            .unwrap_or_default();
        let layer_from_galley = TSTransform::from_translation(galley_pos_in_layer.to_vec2());
        let galley_from_layer = layer_from_galley.inverse();
        let layer_from_global = global_from_layer.inverse();
        let galley_from_global = galley_from_layer * layer_from_global;
        let global_from_galley = global_from_layer * layer_from_galley;

        if response.hovered() {
            ui.set_cursor_icon(CursorIcon::Text);
        }

        self.any_hovered |= response.hovered();
        self.is_dragging |= response.is_pointer_button_down_on(); // we don't want the initial latency of drag vs click decision

        let old_selection = self.selection;

        let mut cursor_state = self.cursor_for(ui, response, global_from_galley, galley);

        let old_range = cursor_state.range(galley);

        if let Some(pointer_pos) = ui.ctx().pointer_interact_pos()
            && response.contains_pointer()
        {
            let cursor_at_pointer =
                galley.cursor_from_pos((galley_from_global * pointer_pos).to_vec2());

            // This is where we handle start-of-drag and double-click-to-select.
            // Actual drag-to-select happens elsewhere.
            let dragged = false;
            let shift = ui.input(|i| i.modifiers.shift);

            if shift
                && let Some(granular) = &self.granular_drag
                && granular.anchor_min.widget_id == response.id
            {
                // A shift-click in the widget with the double- or triple-clicked word/line,
                // which should stay selected:
                cursor_state.set_granular_drag(Some(GranularDragSelect {
                    granularity: granular.granularity,
                    anchor: CCursorRange::two(
                        granular.anchor_min.ccursor,
                        granular.anchor_max.ccursor,
                    ),
                }));
            }

            cursor_state.pointer_interaction(ui, response, cursor_at_pointer, galley, dragged);

            if shift && self.granular_drag.is_some() {
                // A shift-click extending a double- or triple-click selection:
                // keep the original word/line as the anchor (see `on_begin_pass`).
                // If the anchor is in another widget, `cursor_for` has already
                // extended the selection relative to it.
            } else if let Some(granular) = cursor_state.granular_drag() {
                // If this was a double- or triple-click, remember the clicked word/line
                // so that dragging extends the selection by that granularity:
                let [anchor_min, anchor_max] = if let Some(selection) = &self.selection
                    && shift
                    && selection.secondary.widget_id != response.id
                {
                    // A shift-double-click extending a selection that is anchored in another widget.
                    // `cursor_state` only sees the edge of this widget, so use the real anchor:
                    [selection.secondary; 2]
                } else {
                    granular.anchor.sorted_cursors().map(|ccursor| {
                        WidgetTextCursor::new(response.id, ccursor, global_from_galley, galley)
                    })
                };
                self.granular_drag = Some(GranularDrag {
                    granularity: granular.granularity,
                    anchor_min,
                    anchor_max,
                });
            }
        }

        if let Some(mut cursor_range) = cursor_state.range(galley) {
            let galley_rect = global_from_galley * Rect::from_min_size(Pos2::ZERO, galley.size());
            self.selection_bbox_this_frame |= galley_rect;

            if let Some(selection) = &self.selection
                && selection.primary.widget_id == response.id
                && process_selection_key_events(ui.ctx(), galley, response.id, &mut cursor_range)
            {
                // The keyboard changed the selection, so forget any double- or triple-clicked word/line:
                self.granular_drag = None;
            }

            if got_copy_event(ui.ctx()) || self.report_selection {
                // In a multi-widget selection, an endpoint sitting at the edge of a widget
                // produces an empty range there. Skip it instead of passing it to `copy_text`,
                // which treats an empty range as "copy the whole label".
                let is_multi_widget_endpoint = self.selection.is_some_and(|selection| {
                    selection.primary.widget_id != selection.secondary.widget_id
                        && (selection.primary.widget_id == response.id
                            || selection.secondary.widget_id == response.id)
                });
                if !is_multi_widget_endpoint || !cursor_range.is_empty() {
                    self.copy_text(galley_rect, galley, &cursor_range);
                }
            }

            cursor_state.set_char_range(Some(cursor_range));
        }

        // Look for changes due to keyboard and/or mouse interaction:
        let new_range = cursor_state.range(galley);
        let selection_changed = old_range != new_range;
        self.selection_is_dirty |= selection_changed;

        if let (true, Some(range)) = (selection_changed, new_range) {
            // --------------
            // Store results:

            if let Some(selection) = &mut self.selection {
                let primary_changed = Some(range.primary) != old_range.map(|r| r.primary);
                let secondary_changed = Some(range.secondary) != old_range.map(|r| r.secondary);

                selection.layer_id = response.layer_id;

                if primary_changed || !ui.style().interaction.multi_widget_text_select {
                    selection.primary =
                        WidgetTextCursor::new(widget_id, range.primary, global_from_galley, galley);
                    self.has_reached_primary = true;
                }
                if secondary_changed || !ui.style().interaction.multi_widget_text_select {
                    selection.secondary = WidgetTextCursor::new(
                        widget_id,
                        range.secondary,
                        global_from_galley,
                        galley,
                    );
                    self.has_reached_secondary = true;
                }
            } else {
                // Start of a new selection
                self.selection = Some(CurrentSelection {
                    layer_id: response.layer_id,
                    primary: WidgetTextCursor::new(
                        widget_id,
                        range.primary,
                        global_from_galley,
                        galley,
                    ),
                    secondary: WidgetTextCursor::new(
                        widget_id,
                        range.secondary,
                        global_from_galley,
                        galley,
                    ),
                });
                self.has_reached_primary = true;
                self.has_reached_secondary = true;
            }
        }

        // Scroll containing ScrollArea on cursor change:
        if let Some(range) = new_range {
            let old_primary = old_selection.map(|s| s.primary);
            let new_primary = self.selection.as_ref().map(|s| s.primary);
            if let Some(new_primary) = new_primary {
                let primary_changed = old_primary.is_none_or(|old| {
                    old.widget_id != new_primary.widget_id || old.ccursor != new_primary.ccursor
                });
                if primary_changed && new_primary.widget_id == widget_id {
                    let is_fully_visible = ui.clip_rect().contains_rect(response.rect); // TODO(emilk): remove this HACK workaround for https://github.com/emilk/egui/issues/1531
                    if selection_changed && !is_fully_visible {
                        // Scroll to keep primary cursor in view:
                        let row_height = estimate_row_height(galley);
                        let primary_cursor_rect =
                            global_from_galley * cursor_rect(galley, &range.primary, row_height);
                        ui.scroll_to_rect(primary_cursor_rect, None);
                    }
                }
            }
        }

        let cursor_range = cursor_state.range(galley);

        let mut new_vertex_indices = vec![];

        if let Some(cursor_range) = cursor_range {
            paint_text_selection(
                galley,
                ui.visuals(),
                &cursor_range,
                Some(&mut new_vertex_indices),
            );
        }

        super::accesskit_text::update_accesskit_for_text_widget(
            ui.ctx(),
            response.id,
            cursor_range,
            global_from_galley,
            galley,
        );

        new_vertex_indices
    }
}

fn got_copy_event(ctx: &Context) -> bool {
    ctx.input(|i| {
        i.events
            .iter()
            .any(|e| matches!(e, Event::Copy | Event::Cut))
    })
}

/// Returns true if the cursor changed
fn process_selection_key_events(
    ctx: &Context,
    galley: &Galley,
    widget_id: Id,
    cursor_range: &mut CCursorRange,
) -> bool {
    let os = ctx.os();

    let mut changed = false;

    ctx.input(|i| {
        // NOTE: we have a lock on ui/ctx here,
        // so be careful to not call into `ui` or `ctx` again.
        for event in &i.events {
            changed |= cursor_range.on_event(os, event, galley, widget_id);
        }
    });

    changed
}

fn selected_text(galley: &Galley, cursor_range: &CCursorRange) -> String {
    // This logic means we can select everything in an elided label (including the `…`)
    // and still copy the entire un-elided text!
    let everything_is_selected = cursor_range.contains(CCursorRange::select_all(galley));

    let copy_everything = cursor_range.is_empty() || everything_is_selected;

    if copy_everything {
        galley.text().to_owned()
    } else {
        cursor_range.slice_str(galley).to_owned()
    }
}

fn estimate_row_height(galley: &Galley) -> f32 {
    if let Some(placed_row) = galley.rows.first() {
        placed_row.height()
    } else {
        galley.size().y
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{RawInput, ViewportId, ViewportInfo};

    fn child_viewport_input(viewport_id: ViewportId) -> RawInput {
        let mut input = RawInput {
            viewport_id,
            ..Default::default()
        };
        input.viewports.insert(
            viewport_id,
            ViewportInfo {
                parent: Some(ViewportId::ROOT),
                ..Default::default()
            },
        );
        input
    }

    fn test_selection() -> CurrentSelection {
        let cursor = WidgetTextCursor {
            widget_id: Id::unique("selected_label"),
            ccursor: CCursor::default(),
            pos: Pos2::ZERO,
        };
        CurrentSelection {
            layer_id: LayerId::background(),
            primary: cursor,
            secondary: cursor,
        }
    }

    #[test]
    fn viewport_passes_only_clean_up_their_own_label_selection() {
        let ctx = Context::default();
        let child_viewport_id = ViewportId::from_hash_of("child_viewport");
        let plugin = ctx.plugin::<LabelSelectionState>();
        plugin
            .lock()
            .states
            .entry(child_viewport_id)
            .or_default()
            .selection = Some(test_selection());

        let output = ctx.run_ui(RawInput::default(), |_| {});
        assert!(
            plugin
                .lock()
                .states
                .get(&child_viewport_id)
                .is_some_and(ViewportLabelSelectionState::has_selection),
            "a pass in another viewport must not clear the child viewport selection"
        );
        output.drop_without_applying_deltas();

        let output = ctx.run_ui(child_viewport_input(child_viewport_id), |_| {});
        assert!(
            !plugin.lock().has_selection(),
            "the selection must be cleared when its labels disappear from the same viewport"
        );
        output.drop_without_applying_deltas();
    }

    fn run_adjacent_labels_pass(
        ctx: &Context,
        events: Vec<Event>,
        rects: &mut [Rect; 2],
    ) -> crate::FullOutput {
        let mut output = ctx.run_ui(
            RawInput {
                screen_rect: Some(Rect::from_min_size(Pos2::ZERO, crate::vec2(400.0, 100.0))),
                events,
                focused: true,
                ..Default::default()
            },
            |ui| {
                ui.horizontal(|ui| {
                    ui.spacing_mut().item_spacing.x = 0.0;
                    rects[0] = ui.label(crate::RichText::new("b37cc68").monospace()).rect;
                    rects[1] = ui.label(crate::RichText::new(" neighbor").monospace()).rect;
                });
            },
        );
        output.textures_delta.clear();
        output
    }

    fn pointer_button(pos: Pos2, pressed: bool) -> Event {
        Event::PointerButton {
            pos,
            button: crate::PointerButton::Primary,
            pressed,
            modifiers: Default::default(),
        }
    }

    fn copied_text(output: &crate::FullOutput) -> Option<String> {
        output
            .platform_output
            .commands
            .iter()
            .find_map(|cmd| match cmd {
                crate::OutputCommand::CopyText(text) => Some(text.clone()),
                _ => None,
            })
    }

    fn settled_selection(output: &crate::FullOutput) -> Option<String> {
        output
            .platform_output
            .commands
            .iter()
            .find_map(|cmd| match cmd {
                crate::OutputCommand::TextSelectionSettled(text) => Some(text.clone()),
                _ => None,
            })
    }

    /// Regression test for <https://github.com/emilk/egui/issues/9184>:
    /// releasing a multi-widget drag a couple of pixels past a label's right edge
    /// lands at cursor 0 of the neighbouring label, which has an empty range and
    /// must not copy the entire neighbouring label.
    #[test]
    fn multi_widget_drag_released_past_edge_does_not_copy_neighbour() {
        let ctx = Context::default();
        let mut rects = [Rect::NOTHING; 2];

        run_adjacent_labels_pass(&ctx, vec![], &mut rects);

        let from = crate::pos2(rects[0].center().x, rects[0].center().y);
        // 2 px past the right edge of label 0 -> inside the left edge of label 1 (cursor 0).
        let to = crate::pos2(rects[0].right() + 2.0, rects[0].center().y);
        assert!(rects[1].contains(to));

        run_adjacent_labels_pass(
            &ctx,
            vec![Event::PointerMoved(from), pointer_button(from, true)],
            &mut rects,
        );
        run_adjacent_labels_pass(&ctx, vec![Event::PointerMoved(to)], &mut rects);
        let release_output =
            run_adjacent_labels_pass(&ctx, vec![pointer_button(to, false)], &mut rects);

        let settled = settled_selection(&release_output).expect("expected settled selection");
        assert!(
            "b37cc68".ends_with(&settled) && !settled.is_empty(),
            "settled selection should only contain text from the first label, got {settled:?}"
        );

        let copy_output = run_adjacent_labels_pass(&ctx, vec![Event::Copy], &mut rects);
        assert_eq!(copied_text(&copy_output).as_deref(), Some(settled.as_str()));

        // Extending the selection with Shift+ArrowRight from the boundary into the neighbour
        // still works because the endpoint cursor remains in the neighbouring label:
        let shift_right = Event::Key {
            key: crate::Key::ArrowRight,
            physical_key: None,
            pressed: true,
            repeat: false,
            modifiers: crate::Modifiers::SHIFT,
        };
        run_adjacent_labels_pass(&ctx, vec![shift_right.clone()], &mut rects);
        run_adjacent_labels_pass(&ctx, vec![shift_right], &mut rects);
        let extended_copy = run_adjacent_labels_pass(&ctx, vec![Event::Copy], &mut rects);
        assert_eq!(
            copied_text(&extended_copy).as_deref(),
            Some(format!("{settled} n").as_str())
        );
    }

    /// Reverse direction of #9184: dragging left from the second label and releasing
    /// just past its left edge (at the end of the first label) must not copy the first label.
    #[test]
    fn multi_widget_reverse_drag_released_past_edge_does_not_copy_neighbour() {
        let ctx = Context::default();
        let mut rects = [Rect::NOTHING; 2];

        run_adjacent_labels_pass(&ctx, vec![], &mut rects);

        let from = crate::pos2(rects[1].center().x, rects[1].center().y);
        // 1 px left of label 1 -> inside the right edge of label 0 (at galley.end()).
        let to = crate::pos2(rects[1].left() - 1.0, rects[1].center().y);
        assert!(rects[0].contains(to));

        run_adjacent_labels_pass(
            &ctx,
            vec![Event::PointerMoved(from), pointer_button(from, true)],
            &mut rects,
        );
        run_adjacent_labels_pass(&ctx, vec![Event::PointerMoved(to)], &mut rects);
        let release_output =
            run_adjacent_labels_pass(&ctx, vec![pointer_button(to, false)], &mut rects);

        let settled = settled_selection(&release_output).expect("expected settled selection");
        assert!(
            " neighbor".starts_with(&settled) && !settled.is_empty(),
            "settled selection should only contain text from the second label, got {settled:?}"
        );

        let copy_output = run_adjacent_labels_pass(&ctx, vec![Event::Copy], &mut rects);
        assert_eq!(copied_text(&copy_output).as_deref(), Some(settled.as_str()));
    }

    /// Starting a drag at the trailing edge of the first label and dragging into the second
    /// must not copy the first label.
    #[test]
    fn multi_widget_drag_starting_at_edge_does_not_copy_starting_label() {
        let ctx = Context::default();
        let mut rects = [Rect::NOTHING; 2];

        run_adjacent_labels_pass(&ctx, vec![], &mut rects);

        let from = crate::pos2(rects[0].right() - 1.0, rects[0].center().y);
        let to = crate::pos2(rects[1].center().x, rects[1].center().y);
        assert!(rects[0].contains(from));

        run_adjacent_labels_pass(
            &ctx,
            vec![Event::PointerMoved(from), pointer_button(from, true)],
            &mut rects,
        );
        run_adjacent_labels_pass(&ctx, vec![Event::PointerMoved(to)], &mut rects);
        run_adjacent_labels_pass(&ctx, vec![pointer_button(to, false)], &mut rects);

        let copy_output = run_adjacent_labels_pass(&ctx, vec![Event::Copy], &mut rects);
        let copied = copied_text(&copy_output).expect("expected copied text");
        assert!(
            " neighbor".starts_with(&copied) && !copied.is_empty(),
            "copied text should only come from the second label, got {copied:?}"
        );
    }

    /// Single-clicking one label (collapsed selection inside a single widget) still copies
    /// the whole label on Ctrl+C.
    #[test]
    fn single_label_click_still_copies_entire_label() {
        let ctx = Context::default();
        let mut rects = [Rect::NOTHING; 2];

        run_adjacent_labels_pass(&ctx, vec![], &mut rects);

        let pos = rects[0].center();
        run_adjacent_labels_pass(
            &ctx,
            vec![Event::PointerMoved(pos), pointer_button(pos, true)],
            &mut rects,
        );
        run_adjacent_labels_pass(&ctx, vec![pointer_button(pos, false)], &mut rects);

        let copy_output = run_adjacent_labels_pass(&ctx, vec![Event::Copy], &mut rects);
        assert_eq!(copied_text(&copy_output).as_deref(), Some("b37cc68"));
    }
}
