//! How egui responds to pointer and keyboard interaction.

use emath::{NumExt as _, easing::Easing};
use epaint::Stroke;

use crate::{
    Grid,
    ecolor::Color32,
    emath::vec2,
    widgets::{DragValue, reset_button},
};

/// How and when interaction happens.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct Interaction {
    /// How close a widget must be to the mouse to have a chance to register as a click or drag.
    ///
    /// If this is larger than zero, it gets easier to hit widgets,
    /// which is important for e.g. touch screens.
    pub interact_radius: f32,

    /// Radius of the interactive area of the side of a window during drag-to-resize.
    pub resize_grab_radius_side: f32,

    /// Radius of the interactive area of the corner of a window during drag-to-resize.
    pub resize_grab_radius_corner: f32,

    /// If `false`, tooltips will show up anytime you hover anything, even if mouse is still moving
    pub show_tooltips_only_when_still: bool,

    /// Delay in seconds before showing tooltips after the mouse stops moving
    pub tooltip_delay: f32,

    /// If you have waited for a tooltip and then hover some other widget within
    /// this many seconds, then show the new tooltip right away,
    /// skipping [`Self::tooltip_delay`].
    ///
    /// This lets the user quickly move over some dead space to hover the next thing.
    pub tooltip_grace_time: f32,

    /// Can you select the text on a [`crate::Label`] by default?
    pub selectable_labels: bool,

    /// Can the user select text that span multiple labels?
    ///
    /// The default is `true`, but text selection can be slightly glitchy,
    /// so you may want to disable it.
    pub multi_widget_text_select: bool,
}

/// A hover highlight that appears after a delay and then fades in.
///
/// This avoids distracting flashes when the pointer merely passes over something,
/// such as the resize line between two panels.
///
/// The delay is primarily intended for large highlights, i.e. ones that cover a lot of
/// the screen (like a resize line along a whole panel), where flashing is distracting.
/// Small highlights, like on a button, should usually show right away.
///
/// The fade-in takes [`crate::Style::animation_time`].
///
/// See [`crate::Ui::delayed_highlight`].
#[derive(Clone, Copy, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
#[cfg_attr(feature = "serde", serde(default))]
pub struct DelayedHighlight {
    /// How long the pointer must rest on the thing before the highlight starts to appear, in seconds.
    pub delay: f32,

    /// The easing curve of the fade-in.
    pub easing: Easing,
}

impl Default for DelayedHighlight {
    fn default() -> Self {
        Self {
            delay: 0.0,
            easing: Easing::QuadraticIn,
        }
    }
}

impl DelayedHighlight {
    /// How visible the highlight is (0-1), given how long the thing has been hovered.
    pub fn strength(&self, fade_in_time: f32, hover_duration: f32) -> f32 {
        let Self { delay, easing } = *self;
        let t = hover_duration - delay;
        if t < 0.0 {
            0.0
        } else if fade_in_time <= 0.0 {
            1.0
        } else {
            easing.apply((t / fade_in_time).at_most(1.0))
        }
    }

    /// Fade from `idle` towards `highlighted`, by the strength from [`crate::Ui::delayed_highlight`].
    ///
    /// If `idle` is invisible, only the color fades in, so the line doesn't grow from zero width.
    pub fn fade_stroke(idle: Stroke, highlighted: Stroke, strength: f32) -> Stroke {
        if strength <= 0.0 {
            idle
        } else if idle.is_empty() {
            Stroke::new(highlighted.width, Color32::TRANSPARENT).lerp(highlighted, strength)
        } else {
            idle.lerp(highlighted, strength)
        }
    }

    /// Show widgets for editing these settings.
    pub fn ui(&mut self, ui: &mut crate::Ui) {
        let Self { delay, easing } = self;
        ui.horizontal(|ui| {
            ui.label("delay");
            ui.add(
                DragValue::new(delay)
                    .range(0.0..=2.0)
                    .speed(0.01)
                    .suffix(" s"),
            );
            crate::ComboBox::from_id_salt("delayed_highlight_easing")
                .selected_text(format!("{easing:?}"))
                .show_ui(ui, |ui| {
                    for option in Easing::ALL {
                        ui.selectable_value(easing, option, format!("{option:?}"));
                    }
                });
        });
    }
}

/// How a highlight from [`crate::Ui::delayed_highlight`] disappears
/// when the thing is no longer hovered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FadeOut {
    /// Disappear right away.
    Instant,

    /// Fade out over [`crate::Style::animation_time`].
    Animated,
}

impl Default for Interaction {
    fn default() -> Self {
        Self {
            interact_radius: 5.0,
            resize_grab_radius_side: 3.0,
            resize_grab_radius_corner: 10.0,
            show_tooltips_only_when_still: true,
            tooltip_delay: 0.5,
            tooltip_grace_time: 0.2,
            selectable_labels: true,
            multi_widget_text_select: true,
        }
    }
}

impl Interaction {
    pub fn ui(&mut self, ui: &mut crate::Ui) {
        let Self {
            interact_radius,
            resize_grab_radius_side,
            resize_grab_radius_corner,
            show_tooltips_only_when_still,
            tooltip_delay,
            tooltip_grace_time,
            selectable_labels,
            multi_widget_text_select,
        } = self;

        ui.spacing_mut().item_spacing = vec2(12.0, 8.0);

        Grid::new("interaction")
            .num_columns(2)
            .striped(true)
            .show(ui, |ui| {
                ui.label("interact_radius")
                    .on_hover_text("Interact with the closest widget within this radius.");
                ui.add(DragValue::new(interact_radius).range(0.0..=20.0));
                ui.end_row();

                ui.label("resize_grab_radius_side").on_hover_text("Radius of the interactive area of the side of a window during drag-to-resize");
                ui.add(DragValue::new(resize_grab_radius_side).range(0.0..=20.0));
                ui.end_row();

                ui.label("resize_grab_radius_corner").on_hover_text("Radius of the interactive area of the corner of a window during drag-to-resize.");
                ui.add(DragValue::new(resize_grab_radius_corner).range(0.0..=20.0));
                ui.end_row();

                ui.label("Tooltip delay").on_hover_text(
                    "Delay in seconds before showing tooltips after the mouse stops moving",
                );
                ui.add(
                    DragValue::new(tooltip_delay)
                        .range(0.0..=1.0)
                        .speed(0.05)
                        .suffix(" s"),
                );
                ui.end_row();

                ui.label("Tooltip grace time").on_hover_text(
                    "If a tooltip is open and you hover another widget within this grace period, show the next tooltip right away",
                );
                ui.add(
                    DragValue::new(tooltip_grace_time)
                        .range(0.0..=1.0)
                        .speed(0.05)
                        .suffix(" s"),
                );
                ui.end_row();
            });

        ui.checkbox(
            show_tooltips_only_when_still,
            "Only show tooltips if mouse is still",
        );

        ui.horizontal(|ui| {
            ui.checkbox(selectable_labels, "Selectable text in labels");
            if *selectable_labels {
                ui.checkbox(multi_widget_text_select, "Across multiple labels");
            }
        });

        ui.vertical_centered(|ui| reset_button(ui, self, "Reset interaction settings"));
    }
}

#[cfg(test)]
mod delayed_highlight_tests {
    use super::{DelayedHighlight, Easing};

    #[test]
    fn strength() {
        let highlight = DelayedHighlight {
            delay: 0.2,
            easing: Easing::Linear,
        };
        assert_eq!(highlight.strength(0.1, 0.0), 0.0);
        assert_eq!(highlight.strength(0.1, 0.2), 0.0);
        assert!((highlight.strength(0.1, 0.25) - 0.5).abs() < 1e-5);
        assert_eq!(highlight.strength(0.1, 0.3), 1.0);
        assert_eq!(highlight.strength(0.1, 10.0), 1.0);

        assert_eq!(highlight.strength(0.0, 0.2), 1.0);
    }
}
