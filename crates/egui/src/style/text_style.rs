//! Text styles and font selection.

use alloc::collections::BTreeMap;
use epaint::text::{FontTweak, FontVariationAxis, HintingTarget, SmoothHinting};

use crate::{
    FontFamily, FontId, Grid, Response, RichText, Ui,
    widgets::{DragValue, Slider, Widget},
};

use super::Style;

/// Alias for a [`FontId`] (font of a certain size).
///
/// The font is found via look-up in [`Style::text_styles`].
/// You can use [`TextStyle::resolve`] to do this lookup.
#[derive(Clone, Debug, Eq, Hash, Ord, PartialEq, PartialOrd)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub enum TextStyle {
    /// Used when small text is needed.
    Small,

    /// Normal labels. Easily readable, doesn't take up too much space.
    Body,

    /// Same size as [`Self::Body`], but used when monospace is important (for code snippets, aligning numbers, etc).
    Monospace,

    /// Buttons. Maybe slightly bigger than [`Self::Body`].
    ///
    /// Signifies that he item can be interacted with.
    Button,

    /// Heading. Probably larger than [`Self::Body`].
    Heading,

    /// A user-chosen style, found in [`Style::text_styles`].
    /// ```
    /// egui::TextStyle::Name("footing".into());
    /// ````
    Name(alloc::sync::Arc<str>),
}

impl core::fmt::Display for TextStyle {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        match self {
            Self::Small => "Small".fmt(f),
            Self::Body => "Body".fmt(f),
            Self::Monospace => "Monospace".fmt(f),
            Self::Button => "Button".fmt(f),
            Self::Heading => "Heading".fmt(f),
            Self::Name(name) => (*name).fmt(f),
        }
    }
}

impl TextStyle {
    /// Look up this [`TextStyle`] in [`Style::text_styles`].
    pub fn resolve(&self, style: &Style) -> FontId {
        style.text_styles.get(self).cloned().unwrap_or_else(|| {
            panic!(
                "Failed to find {:?} in Style::text_styles. Available styles:\n{:#?}",
                self,
                style.text_styles()
            )
        })
    }
}

/// A way to select [`FontId`], either by picking one directly or by using a [`TextStyle`].
#[derive(Debug, Clone)]
pub enum FontSelection {
    /// Default text style - will use [`TextStyle::Body`], unless
    /// [`Style::override_font_id`] or [`Style::override_text_style`] is set.
    Default,

    /// Directly select size and font family
    FontId(FontId),

    /// Use a [`TextStyle`] to look up the [`FontId`] in [`Style::text_styles`].
    Style(TextStyle),
}

impl Default for FontSelection {
    #[inline]
    fn default() -> Self {
        Self::Default
    }
}

impl FontSelection {
    /// Resolve to a [`FontId`].
    ///
    /// On [`Self::Default`] and no override in the style, this will
    /// resolve to [`TextStyle::Body`].
    pub fn resolve(self, style: &Style) -> FontId {
        self.resolve_with_fallback(style, TextStyle::Body.into())
    }

    /// Resolve with a final fallback.
    ///
    /// Fallback is resolved on [`Self::Default`] and no override in the style.
    pub fn resolve_with_fallback(self, style: &Style, fallback: Self) -> FontId {
        match self {
            Self::Default => {
                if let Some(override_font_id) = &style.override_font_id {
                    override_font_id.clone()
                } else if let Some(text_style) = &style.override_text_style {
                    text_style.resolve(style)
                } else {
                    fallback.resolve(style)
                }
            }
            Self::FontId(font_id) => font_id,
            Self::Style(text_style) => text_style.resolve(style),
        }
    }
}

impl From<FontId> for FontSelection {
    #[inline(always)]
    fn from(font_id: FontId) -> Self {
        Self::FontId(font_id)
    }
}

impl From<TextStyle> for FontSelection {
    #[inline(always)]
    fn from(text_style: TextStyle) -> Self {
        Self::Style(text_style)
    }
}

/// The default text styles of the default egui theme.
pub fn default_text_styles() -> BTreeMap<TextStyle, FontId> {
    use FontFamily::{Monospace, Proportional};

    [
        (TextStyle::Small, FontId::new(9.0, Proportional)),
        (TextStyle::Body, FontId::new(13.0, Proportional)),
        (TextStyle::Button, FontId::new(13.0, Proportional)),
        (TextStyle::Heading, FontId::new(18.0, Proportional)),
        (TextStyle::Monospace, FontId::new(13.0, Monospace)),
    ]
    .into()
}

pub(super) fn text_styles_ui(
    ui: &mut Ui,
    text_styles: &mut BTreeMap<TextStyle, FontId>,
) -> Response {
    ui.vertical(|ui| {
        crate::Grid::new("text_styles").show(ui, |ui| {
            for (text_style, font_id) in &mut *text_styles {
                ui.label(RichText::new(text_style.to_string()).font(font_id.clone()));
                crate::introspection::font_id_ui(ui, font_id);
                ui.end_row();
            }
        });
        crate::reset_button_with(ui, text_styles, "Reset text styles", default_text_styles());
    })
    .response
}

/// Show a UI for editing a [`FontTweak`].
///
/// `axes` are the variation axes of the font this tweak applies to, as returned by
/// [`epaint::text::FontData::variation_axes`]. When non-empty, the variation
/// coordinates are shown as named sliders pre-populated with each axis' valid range
/// and default value, so the user doesn't have to guess tags and numbers. Pass an
/// empty slice if the axes are unknown (e.g. a static font) to fall back to
/// free-form tag/value entry.
///
/// [`Widget for &mut FontTweak`](FontTweak) calls this with no axes.
pub fn font_tweak_ui(ui: &mut Ui, tweak: &mut FontTweak, axes: &[FontVariationAxis]) -> Response {
    let original: FontTweak = tweak.clone();

    let mut response = Grid::new("font_tweak")
        .num_columns(2)
        .show(ui, |ui| {
            let FontTweak {
                scale,
                y_offset_factor,
                y_offset,
                hinting,
                hinting_target,
                coords,
                thin_space_width,
                tab_size,
                subpixel_binning,
            } = tweak;

            ui.label("Scale");
            let speed = *scale * 0.01;
            ui.add(DragValue::new(scale).range(0.01..=10.0).speed(speed));
            ui.end_row();

            ui.label("y_offset_factor");
            ui.add(DragValue::new(y_offset_factor).speed(-0.0025));
            ui.end_row();

            ui.label("y_offset");
            ui.add(DragValue::new(y_offset).speed(-0.02));
            ui.end_row();

            ui.label("hinting");
            ui.horizontal(|ui| {
                ui.radio_value(hinting, Some(true), "on");
                ui.radio_value(hinting, Some(false), "off");
                ui.radio_value(hinting, None, "default");
            });
            ui.end_row();

            ui.label("hinting_target")
                .on_hover_text("How aggressively to snap glyph outlines to the pixel grid. Only matters when hinting is enabled.");
            ui.vertical(|ui| {
                ui.horizontal(|ui| {
                    let is_mono = matches!(hinting_target, HintingTarget::Mono);
                    if ui
                        .radio(!is_mono, "Smooth")
                        .on_hover_text("Hinting tuned for anti-aliased rendering. The normal choice.")
                        .clicked()
                        && is_mono
                    {
                        *hinting_target = HintingTarget::default();
                    }
                    if ui
                        .radio(is_mono, "Mono")
                        .on_hover_text(
                            "Strongest hinting (designed for 1-bit rendering). Sharpest, but \
                             distorts glyph weight across sizes.",
                        )
                        .clicked()
                    {
                        *hinting_target = HintingTarget::Mono;
                    }
                    if ui
                        .button("Reset")
                        .on_hover_text("Reset the hinting target to its default.")
                        .clicked()
                    {
                        *hinting_target = HintingTarget::default();
                    }
                });
                if let HintingTarget::Smooth(SmoothHinting {
                    light,
                    symmetric_rendering,
                    preserve_linear_metrics,
                }) = hinting_target
                {
                    ui.checkbox(light, "light").on_hover_text(
                        "Hint only vertically, preserving the font's horizontal proportions \
                         (softer). Off also fits horizontally.",
                    );
                    ui.checkbox(symmetric_rendering, "symmetric_rendering").on_hover_text(
                        "Render glyphs the same regardless of sub-pixel position (good for \
                         caching/animation), but can blur stems. Only affects interpreter-hinted fonts.",
                    );
                    ui.checkbox(preserve_linear_metrics, "preserve_linear_metrics").on_hover_text(
                        "Keep spacing independent of hinting. Off lets the hinter snap \
                         horizontally for crisper vertical stems on low-dpi screens.",
                    );
                }
            });
            ui.end_row();

            ui.label("subpixel_binning");
            ui.horizontal(|ui| {
                ui.radio_value(subpixel_binning, Some(true), "on");
                ui.radio_value(subpixel_binning, Some(false), "off");
                ui.radio_value(subpixel_binning, None, "default");
            });
            ui.end_row();

            ui.label("thin_space_width");
            ui.horizontal(|ui| {
                ui.add(
                    DragValue::new(thin_space_width)
                        .range(0.0..=1.0)
                        .speed(0.01),
                );
                ui.label("1\u{2009}234\u{2009}567\u{2009}890");
            });
            ui.end_row();

            ui.label("tab_size");
            ui.add(DragValue::new(tab_size).range(0.0..=16.0).speed(0.1));
            ui.end_row();

            // Show variation axes if we have them:
            for axis in axes.iter().filter(|axis| !axis.hidden) {
                match &axis.name {
                    Some(name) => ui.label(format!("{name} ({})", axis.tag)),
                    None => ui.label(axis.tag.to_string()),
                };

                let existing = coords.as_ref().iter().position(|(tag, _)| *tag == axis.tag);
                let mut value = existing.map_or(axis.default, |i| coords.as_ref()[i].1);

                ui.horizontal(|ui| {
                    if ui.add(Slider::new(&mut value, axis.range)).changed() {
                        match existing {
                            Some(i) => coords.as_mut()[i].1 = value,
                            None => coords.push(axis.tag, value),
                        }
                    }
                    // Let the user drop the override and fall back to the font default:
                    if existing.is_some()
                        && ui
                            .small_button("⟲")
                            .on_hover_text("Reset to the font's default value")
                            .clicked()
                        && let Some(i) =
                            coords.as_ref().iter().position(|(tag, _)| *tag == axis.tag)
                    {
                        coords.remove(i);
                    }
                });
                ui.end_row();
            }

            if ui.button("Reset").clicked() {
                *tweak = Default::default();
            }
        })
        .response;

    if *tweak != original {
        response.mark_changed();
    }

    response
}

impl Widget for &mut FontTweak {
    fn ui(self, ui: &mut Ui) -> Response {
        font_tweak_ui(ui, self, &[])
    }
}
