use ahash::HashMap;

use crate::{Id, IdMap, LayerId, Rect, Sense, WidgetInfo};

/// Used to store each widget's [Id], [Rect] and [Sense] each frame.
///
/// Used to check which widget gets input when a user clicks somewhere.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct WidgetRect {
    /// The globally unique widget id.
    ///
    /// For interactive widgets, this better be globally unique.
    /// If not there will be weird bugs,
    /// and also big red warning test on the screen in debug builds
    /// (see [`crate::Options::warn_on_id_clash`]).
    ///
    /// You can ensure globally unique ids using [`crate::Ui::push_id`].
    ///
    /// For the [`WidgetRect`] of a [`crate::Ui`] this is the
    /// [`crate::Ui::unique_id`] of that [`crate::Ui`].
    pub id: Id,

    /// The [`crate::Ui::unique_id`] of the parent [`crate::Ui`] that hosts this widget.
    ///
    /// Used by debug checks to distinguish true id-instability from
    /// cascading id shifts caused by a parent Ui's auto-id changing.
    pub parent_id: Id,

    /// What layer the widget is on.
    pub layer_id: LayerId,

    /// The full widget rectangle, in local layer coordinates.
    pub rect: Rect,

    /// Where the widget is, in local layer coordinates.
    ///
    /// This is after clipping with the parent ui clip rect.
    pub interact_rect: Rect,

    /// How the widget responds to interaction.
    ///
    /// Note: if [`Self::enabled`] is `false`, then
    /// the widget _effectively_ doesn't sense anything,
    /// but can still have the same `Sense`.
    /// This is because the sense informs the styling of the widget,
    /// but we don't want to change the style when a widget is disabled
    /// (that is handled by the `Painter` directly).
    pub sense: Sense,

    /// Is the widget enabled?
    pub enabled: bool,

    /// Is the widget visible?
    ///
    /// Invisible widgets (see [`crate::Ui::is_visible`]) are not exposed to accessibility.
    pub visible: bool,
}

impl WidgetRect {
    pub fn transform(self, transform: emath::TSTransform) -> Self {
        let Self {
            id,
            parent_id,
            layer_id,
            rect,
            interact_rect,
            sense,
            enabled,
            visible,
        } = self;
        let rect = transform * rect;
        let interact_rect = transform * interact_rect;
        Self {
            id,
            parent_id,
            layer_id,
            // A layer transform may mirror its layer (negative scaling is valid,
            // see [`emath::TSTransform::is_valid`]), which swaps the corners.
            // Normalize so the rects stay valid regions: hit-testing discards
            // non-positive rectangles.
            rect: Rect::from_two_pos(rect.min, rect.max),
            interact_rect: Rect::from_two_pos(interact_rect.min, interact_rect.max),
            sense,
            enabled,
            visible,
        }
    }
}

/// How to handle multiple calls to [`crate::Response::interact`] and [`crate::Ui::interact_opt`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct InteractOptions {
    /// If we call interact on the same widget multiple times,
    /// should we move it to the top on subsequent calls?
    pub move_to_top: bool,
}

#[expect(clippy::derivable_impls)] // Nice to be explicit
impl Default for InteractOptions {
    fn default() -> Self {
        Self { move_to_top: false }
    }
}

/// Stores the [`WidgetRect`]s of all widgets generated during a single egui update/frame.
///
/// All [`crate::Ui`]s have a [`WidgetRect`]. It is created in [`crate::Ui::new`] with [`Rect::NOTHING`]
/// and updated with the correct [`Rect`] when the [`crate::Ui`] is dropped.
#[derive(Default, Clone)]
pub struct WidgetRects {
    /// All widgets, in painting order.
    by_layer: HashMap<LayerId, Vec<WidgetRect>>,

    /// All widgets, by id, and their order in their respective layer
    by_id: IdMap<(usize, WidgetRect)>,

    /// Info about some widgets.
    ///
    /// Only filled in if the widget is interacted with,
    /// or if this is a debug build.
    infos: IdMap<WidgetInfo>,
}

impl PartialEq for WidgetRects {
    fn eq(&self, other: &Self) -> bool {
        self.by_layer == other.by_layer
    }
}

impl WidgetRects {
    /// All known layers with widgets.
    pub fn layer_ids(&self) -> impl ExactSizeIterator<Item = LayerId> + '_ {
        self.by_layer.keys().copied()
    }

    pub fn layers(&self) -> impl Iterator<Item = (&LayerId, &[WidgetRect])> + '_ {
        self.by_layer
            .iter()
            .map(|(layer_id, rects)| (layer_id, &rects[..]))
    }

    #[inline]
    pub fn get(&self, id: Id) -> Option<&WidgetRect> {
        self.by_id.get(&id).map(|(_, w)| w)
    }

    /// In which layer, and in which order in that layer?
    pub fn order(&self, id: Id) -> Option<(LayerId, usize)> {
        self.by_id.get(&id).map(|(idx, w)| (w.layer_id, *idx))
    }

    #[inline]
    pub fn contains(&self, id: Id) -> bool {
        self.by_id.contains_key(&id)
    }

    /// All widgets in this layer, sorted back-to-front.
    #[inline]
    pub fn get_layer(&self, layer_id: LayerId) -> impl Iterator<Item = &WidgetRect> + '_ {
        self.by_layer.get(&layer_id).into_iter().flatten()
    }

    /// Enabled widgets in this layer that can take keyboard focus, in the order they were added.
    pub(crate) fn focusable_widgets_in_layer(
        &self,
        layer_id: LayerId,
    ) -> impl Iterator<Item = Id> + '_ {
        self.get_layer(layer_id)
            .filter(|widget| widget.enabled && widget.sense.is_focusable())
            .map(|widget| widget.id)
    }

    /// Clear the contents while retaining allocated memory.
    pub fn clear(&mut self) {
        let Self {
            by_layer,
            by_id,
            infos,
        } = self;

        #[expect(clippy::iter_over_hash_type)]
        for rects in by_layer.values_mut() {
            rects.clear();
        }

        by_id.clear();

        infos.clear();
    }

    /// Insert the given widget rect in the given layer.
    pub fn insert(&mut self, layer_id: LayerId, widget_rect: WidgetRect, options: InteractOptions) {
        let Self {
            by_layer,
            by_id,
            infos: _,
        } = self;

        let InteractOptions { move_to_top } = options;

        let mut shift_layer_index_after = None;

        let layer_widgets = by_layer.entry(layer_id).or_default();

        match by_id.entry(widget_rect.id) {
            std::collections::hash_map::Entry::Vacant(entry) => {
                // A new widget
                let idx_in_layer = layer_widgets.len();
                entry.insert((idx_in_layer, widget_rect));
                layer_widgets.push(widget_rect);
            }
            std::collections::hash_map::Entry::Occupied(mut entry) => {
                // This is a known widget, but we might need to update it!
                // e.g. calling `response.interact(…)` to add more interaction.
                let (idx_in_layer, existing) = entry.get_mut();

                // Update it:
                existing.rect = widget_rect.rect; // last wins
                existing.interact_rect = widget_rect.interact_rect; // last wins
                existing.sense |= widget_rect.sense;
                existing.enabled |= widget_rect.enabled;
                existing.visible |= widget_rect.visible;

                if existing.layer_id == widget_rect.layer_id {
                    if move_to_top {
                        layer_widgets.remove(*idx_in_layer);
                        shift_layer_index_after = Some(*idx_in_layer);
                        *idx_in_layer = layer_widgets.len();
                        layer_widgets.push(*existing);
                    } else {
                        layer_widgets[*idx_in_layer] = *existing;
                    }
                } else if cfg!(debug_assertions) {
                    panic!(
                        "DEBUG ASSERT: Widget {:?} changed layer_id during the frame from {:?} to {:?}",
                        widget_rect.id, existing.layer_id, widget_rect.layer_id
                    );
                }
            }
        }

        if let Some(shift_start) = shift_layer_index_after {
            #[expect(clippy::needless_range_loop)]
            for i in shift_start..layer_widgets.len() {
                let w = &layer_widgets[i];
                if let Some((idx_in_by_id, _)) = by_id.get_mut(&w.id) {
                    *idx_in_by_id = i;
                }
            }
        }
    }

    pub fn set_info(&mut self, id: Id, info: WidgetInfo) {
        self.infos.insert(id, info);
    }

    pub fn info(&self, id: Id) -> Option<&WidgetInfo> {
        self.infos.get(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Context, Event, Pos2, RawInput, vec2};
    use emath::TSTransform;

    fn empty_input() -> RawInput {
        RawInput {
            screen_rect: Some(Rect::from_min_size(Pos2::ZERO, vec2(200.0, 200.0))),
            ..Default::default()
        }
    }

    /// A layer transform may mirror its layer: negative scaling is valid (see
    /// [`emath::TSTransform::is_valid`]). Mirroring swaps the corners of every
    /// widget rect, and hit-testing discards non-positive rectangles, so an
    /// un-normalized transform makes everything in a mirrored layer
    /// non-interactive.
    #[test]
    fn mirrored_layer_widgets_are_still_hoverable() {
        let ctx = Context::default();
        let mut button_center = Pos2::ZERO;

        let mut output = ctx.run_ui(empty_input(), |ui| {
            button_center = ui.button("mirror me").rect.center();
        });
        output.textures_delta.clear();

        let layer_id = LayerId::background();
        ctx.set_transform_layer(
            layer_id,
            TSTransform::new(button_center.to_vec2() * 2.0, -1.0),
        );

        let mut hovered = false;
        let mut contains_pointer = false;
        let mut output = ctx.run_ui(
            RawInput {
                events: vec![Event::PointerMoved(button_center)],
                ..empty_input()
            },
            |ui| {
                let response = ui.button("mirror me");
                hovered = response.hovered();
                contains_pointer = response.contains_pointer();
            },
        );
        output.textures_delta.clear();

        assert!(
            hovered,
            "a widget in a mirrored layer should still be hoverable \
             (button center {button_center:?}, contains_pointer: {contains_pointer})"
        );
    }
}
