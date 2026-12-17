#![expect(clippy::mem_forget)]

use alloc::sync::Arc;

use ahash::HashMap;
use ecolor::Color32;
use emath::{GuiRounding as _, OrderedFloat, vec2};
use self_cell::self_cell;
use skrifa::{GlyphId, MetadataProvider as _};
use vello_cpu::{color, kurbo};

use crate::{
    ColorImage, TextOptions,
    text::{
        FontTweak, GlyphBitmap, SubpixelOrder, VariationCoords,
        font_data::Blob,
        glyph_atlas::SubpixelBin,
        styled_metrics::{LocationHash, StyledMetrics},
        unicode::invisible_char,
    },
};

/// A glyph id and its advance, as resolved from a `char` in one [`FontFace`].
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct GlyphInfo {
    /// Doesn't need to be unique.
    ///
    /// Is `None` for a special "invisible" glyph.
    pub(crate) id: Option<GlyphId>,

    /// In [`skrifa`]s "unscaled" coordinate system.
    pub advance_width_unscaled: OrderedFloat<f32>,
}

impl GlyphInfo {
    /// A valid, but invisible, glyph of zero-width.
    pub const INVISIBLE: Self = Self {
        id: None,
        advance_width_unscaled: OrderedFloat(0.0),
    };
}

/// Result of resolving a `char` to a [`GlyphId`] within a single [`FontFace`].
///
/// Location-independent: only depends on the font's charmap and `FontTweak`,
/// not on variable-font variation coordinates.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(super) enum GlyphIdResolution {
    /// A real, visible glyph.
    Glyph(GlyphId),

    /// A valid char, but rendered as zero-width (control chars, joiners, …).
    Invisible,
}

// ----------------------------------------------------------------------------

/// The parsed `skrifa` views into a font file, borrowing from the file's [`Blob`].
struct DependentFontData<'a> {
    skrifa: skrifa::FontRef<'a>,

    /// Index of this face in the font file (a font collection, e.g. `.ttc`, holds several).
    #[cfg(feature = "color_fonts")]
    index: u32,

    /// Does the font have a `COLR`, `sbix`, `CBDT`, or `EBDT` table?
    #[cfg(feature = "color_fonts")]
    has_color_glyphs: bool,

    charmap: skrifa::charmap::Charmap<'a>,
    outline_glyphs: skrifa::outline::OutlineGlyphCollection<'a>,
    metrics: skrifa::metrics::Metrics,

    /// `None` if hinting is off, or if the font cannot be hinted.
    hinting: Option<Hinting>,
}

/// The hinter of a font, together with the engine it was built with.
struct Hinting {
    instance: skrifa::outline::HintingInstance,

    /// Reused each time we reconfigure `instance`. See [`hinting_engine`].
    engine: skrifa::outline::Engine,
}

self_cell! {
    /// A font file together with the parsed [`DependentFontData`] that borrows from it.
    struct FontCell {
        owner: Blob,

        #[covariant]
        dependent: DependentFontData,
    }
}

impl FontCell {
    fn px_scale_factor(&self, scale: f32) -> f32 {
        let units_per_em = self.borrow_dependent().metrics.units_per_em as f32;
        scale / units_per_em
    }

    /// Render a glyph to a bitmap: a color glyph if the font has one, else the outline as coverage.
    ///
    /// Returns `None` if the glyph has neither (e.g. a space).
    fn rasterize_glyph(
        &mut self,
        metrics: &StyledMetrics,
        glyph_id: GlyphId,
        bin: SubpixelBin,
        hinting_target: skrifa::outline::Target,
        subpixel_order: Option<SubpixelOrder>,
    ) -> Option<GlyphBitmap> {
        let location: skrifa::instance::LocationRef<'_> = (&metrics.location).into();

        // Color emoji fonts often have empty outlines next to their bitmap or `COLR` glyphs,
        // so try those first:
        core::cfg_select! {
            feature = "color_fonts" => {
                if let Some(bitmap) = self.rasterize_color_glyph(metrics, glyph_id, location) {
                    return Some(bitmap);
                }
            }
            _ => {}
        }

        let mut path = kurbo::BezPath::new();
        let mut pen = VelloPen {
            path: &mut path,
            x_offset: bin.as_float() as f64,
        };

        self.with_dependent_mut(|_, font_data| {
            let outline = font_data.outline_glyphs.get(glyph_id)?;

            if let Some(Hinting { instance, engine }) = &mut font_data.hinting {
                let size = skrifa::instance::Size::new(metrics.scale);
                if instance.size() != size
                    || !same_location(instance.location(), location)
                    || instance.target() != hinting_target
                {
                    let options = skrifa::outline::HintingOptions {
                        engine: engine.clone(),
                        target: hinting_target,
                    };
                    instance
                        .reconfigure(&font_data.outline_glyphs, size, location, options)
                        .ok()?;
                }
                let draw_settings = skrifa::outline::DrawSettings::hinted(instance, false);
                outline.draw(draw_settings, &mut pen).ok()?;
            } else {
                let draw_settings = skrifa::outline::DrawSettings::unhinted(
                    skrifa::instance::Size::new(metrics.scale),
                    location,
                );
                outline.draw(draw_settings, &mut pen).ok()?;
            }

            Some(())
        })?;

        let bounds = path.control_box().expand();
        if bounds.width() == 0.0 || bounds.height() == 0.0 {
            return None;
        }
        // The LCD filter spreads coverage up to two subpixels sideways: a pixel on each side.
        let pad = if subpixel_order.is_some() { 1.0 } else { 0.0 };
        let left = bounds.x0 - pad;
        let width = (bounds.width() + 2.0 * pad) as u16;
        let height = bounds.height() as u16;

        let pixels = match subpixel_order {
            None => fill_path(&path, left, bounds.y0, 1, width, height)
                .data_as_u8_slice()
                .chunks_exact(4)
                .map(|px| Color32::from_rgba_premultiplied(px[0], px[1], px[2], px[3]))
                .collect(),
            Some(order) => {
                let samples = fill_path(&path, left, bounds.y0, 3, width.checked_mul(3)?, height);
                lcd_coverage(samples.data_as_u8_slice(), width as usize, order)
            }
        };
        let image = ColorImage::new([width as usize, height as usize], pixels);

        Some(GlyphBitmap {
            image,
            offset_px: vec2(left as f32, bounds.y0 as f32),
            is_color: false,
        })
    }

    /// Does this glyph have a color bitmap (`sbix`, `CBDT`) or a `COLR` paint graph?
    ///
    /// Monochrome/grayscale bitmaps (e.g. `EBDT` strikes in MS Gothic) are not color glyphs:
    /// they must be tinted with the text color, so they go through the outline path.
    #[cfg(feature = "color_fonts")]
    fn has_color_glyph(&self, glyph_id: GlyphId, size: skrifa::instance::Size) -> bool {
        let font_data = self.borrow_dependent();
        font_data.has_color_glyphs
            && (font_data.skrifa.color_glyphs().get(glyph_id).is_some()
                || font_data
                    .skrifa
                    .bitmap_strikes()
                    .glyph_for_size(size, glyph_id)
                    .is_some_and(|glyph| is_color_bitmap(&glyph.data)))
    }

    /// Rasterize a bitmap (`sbix`, `CBDT`) or `COLR` glyph, e.g. a color emoji.
    ///
    /// Returns `None` if the glyph has neither.
    ///
    /// Never sub-pixel positioned: [`crate::text::glyph_atlas::GlyphAtlas::allocate_outline`]
    /// bins color glyphs to whole pixels.
    #[cfg(feature = "color_fonts")]
    fn rasterize_color_glyph(
        &self,
        metrics: &StyledMetrics,
        glyph_id: GlyphId,
        location: skrifa::instance::LocationRef<'_>,
    ) -> Option<GlyphBitmap> {
        use vello_cpu::peniko;

        let font_data = self.borrow_dependent();
        let font_size_px = metrics.scale;
        let size = skrifa::instance::Size::new(font_size_px);

        if !self.has_color_glyph(glyph_id, size) || font_size_px == 0.0 || !font_size_px.is_finite()
        {
            return None;
        }

        // We don't know the bounds of the glyph up front, so we render it onto a
        // canvas with room for one em on each side of the em box, then crop.
        let canvas_size = (3.0 * font_size_px)
            .ceil()
            .clamp(1.0, crate::text::MAX_GLYPH_SIZE as f32) as u16;
        let origin_x = font_size_px as f64;
        let origin_y = 2.0 * font_size_px as f64;

        let font = peniko::FontData::new(
            peniko::Blob::new(Arc::clone(self.borrow_owner())),
            font_data.index,
        );
        let coords: Vec<i16> = location.coords().iter().map(|c| c.to_bits()).collect();

        let mut ctx =
            vello_cpu::RenderContext::new_with(canvas_size, canvas_size, render_settings());
        let mut resources = vello_cpu::Resources::new();
        ctx.set_paint(color::OpaqueColor::<color::Srgb>::WHITE);
        ctx.glyph_run(&mut resources, &font)
            .font_size(font_size_px)
            .hint(false)
            .normalized_coords(&coords)
            .fill_glyphs(core::iter::once(vello_cpu::Glyph {
                id: glyph_id.to_u32(),
                x: origin_x as f32,
                y: origin_y as f32,
            }))
            .ok()?;
        let mut pixmap = vello_cpu::Pixmap::new(canvas_size, canvas_size);
        ctx.flush();
        ctx.render(&mut pixmap, &mut resources);

        let canvas_size = canvas_size as usize;
        let pixels = pixmap.data_as_u8_slice();
        let alpha_at = |x: usize, y: usize| pixels[4 * (y * canvas_size + x) + 3];

        // Crop to the painted pixels:
        let mut min = [canvas_size, canvas_size];
        let mut max = [0, 0];
        for y in 0..canvas_size {
            for x in 0..canvas_size {
                if alpha_at(x, y) != 0 {
                    min = [min[0].min(x), min[1].min(y)];
                    max = [max[0].max(x + 1), max[1].max(y + 1)];
                }
            }
        }
        if max[0] <= min[0] || max[1] <= min[1] {
            return None; // Nothing painted
        }
        let width = max[0] - min[0];
        let height = max[1] - min[1];

        let cropped: Vec<Color32> = (min[1]..max[1])
            .flat_map(|y| (min[0]..max[0]).map(move |x| (x, y)))
            .map(|(x, y)| {
                let i = 4 * (y * canvas_size + x);
                // `vello_cpu::Pixmap` holds premultiplied RGBA8:
                Color32::from_rgba_premultiplied(
                    pixels[i],
                    pixels[i + 1],
                    pixels[i + 2],
                    pixels[i + 3],
                )
            })
            .collect();

        Some(GlyphBitmap {
            image: ColorImage::new([width, height], cropped),
            offset_px: vec2(
                min[0] as f32 - origin_x as f32,
                min[1] as f32 - origin_y as f32,
            ),
            is_color: true,
        })
    }
}

impl Hinting {
    /// Returns `None` if hinting is off, or if the font cannot be hinted.
    fn new(
        hinting_enabled: bool,
        outlines: &skrifa::outline::OutlineGlyphCollection<'_>,
    ) -> Option<Self> {
        if !hinting_enabled {
            return None;
        }
        let engine = hinting_engine(outlines);

        // The size is `unscaled()`, so the first glyph we draw always reconfigures
        // this with the real size and target.
        let instance = skrifa::outline::HintingInstance::new(
            outlines,
            skrifa::instance::Size::unscaled(),
            skrifa::instance::LocationRef::default(),
            engine.clone(),
        )
        .ok()?;
        Some(Self { instance, engine })
    }
}

/// Pick the hinting engine for a font, like [`skrifa::outline::Engine::AutoFallback`] does.
///
/// For the auto-hinter, this also computes the font's glyph styles.
/// Without them, skrifa computes them again on every `reconfigure`,
/// and that scans the whole font. We reconfigure every time the text size changes,
/// so a screen that mixes text sizes would pay this over and over.
fn hinting_engine(
    outlines: &skrifa::outline::OutlineGlyphCollection<'_>,
) -> skrifa::outline::Engine {
    if outlines.prefer_interpreter() {
        skrifa::outline::Engine::Interpreter
    } else {
        skrifa::outline::Engine::Auto(Some(skrifa::outline::GlyphStyles::new(outlines)))
    }
}

/// Do `a` and `b` describe the same point in variation space?
///
/// [`skrifa::outline::HintingInstance::location`] returns the default location as no
/// coordinates at all, while `axes().location(..)` gives one zero per axis, so `[]` and `[0, 0]`
/// must compare equal.
fn same_location(
    a: skrifa::instance::LocationRef<'_>,
    b: skrifa::instance::LocationRef<'_>,
) -> bool {
    a.coords() == b.coords() || (a.is_default() && b.is_default())
}

/// Collects a `skrifa` glyph outline into a `kurbo` path, flipping Y to point down.
struct VelloPen<'a> {
    path: &'a mut kurbo::BezPath,
    x_offset: f64,
}

impl skrifa::outline::OutlinePen for VelloPen<'_> {
    fn move_to(&mut self, x: f32, y: f32) {
        self.path.move_to((x as f64 + self.x_offset, -y as f64));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.path.line_to((x as f64 + self.x_offset, -y as f64));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.path.quad_to(
            (cx0 as f64 + self.x_offset, -cy0 as f64),
            (x as f64 + self.x_offset, -y as f64),
        );
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.path.curve_to(
            (cx0 as f64 + self.x_offset, -cy0 as f64),
            (cx1 as f64 + self.x_offset, -cy1 as f64),
            (x as f64 + self.x_offset, -y as f64),
        );
    }

    fn close(&mut self) {
        self.path.close_path();
    }
}

/// A specific font face.
/// The interface uses points as the unit for everything.
pub struct FontFace {
    name: String,
    font: FontCell,
    tweak: FontTweak,
    subpixel_binning: bool,

    /// The font as seen by `harfrust`, which caches its parsed GSUB/GPOS tables.
    shaper_font: harfrust::Font,

    /// Location-independent: `char → GlyphId | Invisible`.
    ///
    /// Only depends on the font's charmap + `FontTweak`. A miss means the char
    /// is not in this face's repertoire and the fallback chain should be tried.
    glyph_id_cache: HashMap<char, GlyphIdResolution>,

    /// Location-dependent: `(char, LocationHash) → unscaled advance width`.
    ///
    /// Variable fonts can vary advance widths per axis (HVAR table), so this
    /// must be re-keyed per resolved [`skrifa::instance::Location`].
    advance_width_cache: HashMap<(char, LocationHash), OrderedFloat<f32>>,
}

impl FontFace {
    pub fn new(
        options: TextOptions,
        name: String,
        font_data: Blob,
        index: u32,
        tweak: FontTweak,
    ) -> Result<Self, Box<dyn core::error::Error>> {
        let shaper_font =
            harfrust::Font::new(harfrust::font::Blob::from(Arc::clone(&font_data)), index)
                .ok_or_else(|| format!("harfrust failed to parse font {name:?}"))?;

        let font = FontCell::try_new(font_data, |font_data| {
            let skrifa_font =
                skrifa::FontRef::from_index(AsRef::<[u8]>::as_ref(font_data.as_ref()), index)?;

            let charmap = skrifa_font.charmap();
            let glyphs = skrifa_font.outline_glyphs();

            // Note: We use default location here during initialization because
            // the actual weight will be applied via the stored location during rendering.
            // The metrics won't be significantly different at this unscaled size.
            // TODO(emilk): heed location for vertical metrics too (HVAR/MVAR).
            let metrics = skrifa_font.metrics(
                skrifa::instance::Size::unscaled(),
                skrifa::instance::LocationRef::default(),
            );

            let hinting_enabled = tweak.hinting.unwrap_or(options.font_hinting);
            let hinting = Hinting::new(hinting_enabled, &glyphs);

            #[cfg(feature = "color_fonts")]
            let has_color_glyphs = {
                use skrifa::raw::TableProvider as _;
                skrifa_font.colr().is_ok()
                    || skrifa_font.sbix().is_ok()
                    || skrifa_font.cbdt().is_ok()
                    || skrifa_font.ebdt().is_ok()
            };

            Ok::<DependentFontData<'_>, Box<dyn core::error::Error>>(DependentFontData {
                skrifa: skrifa_font,
                #[cfg(feature = "color_fonts")]
                index,
                #[cfg(feature = "color_fonts")]
                has_color_glyphs,
                charmap,
                outline_glyphs: glyphs,
                metrics,
                hinting,
            })
        })?;

        let subpixel_binning = tweak.subpixel_binning.unwrap_or(options.subpixel_binning);

        Ok(Self {
            name,
            font,
            tweak,
            subpixel_binning,
            shaper_font,
            glyph_id_cache: Default::default(),
            advance_width_cache: Default::default(),
        })
    }

    /// Apply new [`TextOptions`]: hinting on/off and sub-pixel binning.
    ///
    /// Anything cached about glyph ids and advances stays valid, since neither affects them.
    pub(crate) fn set_options(&mut self, options: TextOptions) {
        let Self {
            font,
            tweak,
            subpixel_binning,
            ..
        } = self;
        *subpixel_binning = tweak.subpixel_binning.unwrap_or(options.subpixel_binning);
        let hinting_enabled = tweak.hinting.unwrap_or(options.font_hinting);
        font.with_dependent_mut(|_, font_data| {
            font_data.hinting = Hinting::new(hinting_enabled, &font_data.outline_glyphs);
        });
    }

    /// Code points that will always be replaced by the `.notdef` glyph ("tofu").
    ///
    /// See also [`invisible_char`].
    fn ignore_character(&self, chr: char) -> bool {
        use crate::text::FontDefinitions;

        if !FontDefinitions::builtin_font_names().contains(&self.name.as_str()) {
            return false;
        }

        matches!(
            chr,
            // Strip out a religious symbol with secondary nefarious interpretation:
            '\u{534d}' | '\u{5350}' |

            // Ignore ubuntu-specific stuff in `Ubuntu-Light.ttf`:
            '\u{E0FF}' | '\u{EFFD}' | '\u{F0FF}' | '\u{F200}'
        )
    }

    /// The name the font was installed under, i.e. its key in `FontDefinitions::font_data`.
    #[inline]
    pub fn name(&self) -> &str {
        &self.name
    }

    /// Scale factor from the font's unscaled units to `scale` (points or pixels).
    #[inline]
    pub(crate) fn px_scale_factor(&self, scale: f32) -> f32 {
        self.font.px_scale_factor(scale)
    }

    /// An un-ordered iterator over all supported characters.
    pub fn characters(&self) -> impl Iterator<Item = char> + '_ {
        self.font
            .borrow_dependent()
            .charmap
            .mappings()
            .filter_map(|(chr, _)| char::from_u32(chr).filter(|c| !self.ignore_character(*c)))
    }

    /// Resolve a `char` to a [`GlyphId`] within this face.
    ///
    /// Location-independent. Returns `None` when this face cannot represent
    /// the char (the caller should try the fallback chain).
    ///
    /// `\t` and thin spaces share `' '`s glyph id (they just have a custom advance).
    pub(super) fn glyph_id_resolution(&mut self, c: char) -> Option<GlyphIdResolution> {
        if let Some(resolution) = self.glyph_id_cache.get(&c) {
            return Some(*resolution);
        }

        if self.ignore_character(c) {
            return None; // these will result in the `.notdef` glyph ("tofu") when rendering
        }

        let resolution = if c == '\t' || c == '\u{2009}' || c == '\u{202F}' {
            // `\t` and thin spaces are rendered as a space glyph with a custom advance.
            self.glyph_id_resolution(' ')?
        } else if invisible_char(c) {
            GlyphIdResolution::Invisible
        } else {
            let glyph_id = self
                .font
                .borrow_dependent()
                .charmap
                .map(c)
                .filter(|id| *id != GlyphId::NOTDEF)?;
            GlyphIdResolution::Glyph(glyph_id)
        };

        self.glyph_id_cache.insert(c, resolution);
        Some(resolution)
    }

    /// Unscaled advance width for `c` at the given variation location.
    ///
    /// Location-dependent (variable fonts can vary advances via HVAR).
    /// Cached per `(char, LocationHash)`.
    fn advance_width_unscaled(&mut self, c: char, metrics: &StyledMetrics) -> f32 {
        let cache_key = (c, metrics.location_hash);
        if let Some(advance) = self.advance_width_cache.get(&cache_key) {
            return advance.0;
        }

        let advance = match c {
            '\t' => self.tweak.tab_size * self.advance_width_unscaled(' ', metrics),
            '\u{2009}' | '\u{202F}' => {
                // Thin space (U+2009) and narrow no-break space (U+202F),
                // often used as thousands separator.
                self.tweak.thin_space_width * self.advance_width_unscaled(' ', metrics)
            }
            _ => {
                let Some(GlyphIdResolution::Glyph(glyph_id)) = self.glyph_id_resolution(c) else {
                    return 0.0;
                };
                let font_data = self.font.borrow_dependent();
                let glyph_metrics = font_data
                    .skrifa
                    .glyph_metrics(skrifa::instance::Size::unscaled(), &metrics.location);
                glyph_metrics.advance_width(glyph_id).unwrap_or_default()
            }
        };

        self.advance_width_cache.insert(cache_key, advance.into());
        advance
    }

    /// `\n` will result in `None`.
    ///
    /// Caller must pass [`StyledMetrics`] resolved against *this* face so that
    /// variable-font advance widths are looked up at the correct location.
    pub(super) fn glyph_info(&mut self, c: char, metrics: &StyledMetrics) -> Option<GlyphInfo> {
        let resolution = self.glyph_id_resolution(c)?;
        let glyph_info = match resolution {
            GlyphIdResolution::Invisible => GlyphInfo::INVISIBLE,
            GlyphIdResolution::Glyph(glyph_id) => GlyphInfo {
                id: Some(glyph_id),
                advance_width_unscaled: self.advance_width_unscaled(c, metrics).into(),
            },
        };
        Some(glyph_info)
    }

    /// The `.notdef` glyph ("tofu"), rendered in place of chars that no face has.
    pub(super) fn notdef_glyph_info(&self, metrics: &StyledMetrics) -> GlyphInfo {
        let font_data = self.font.borrow_dependent();
        let glyph_metrics = font_data
            .skrifa
            .glyph_metrics(skrifa::instance::Size::unscaled(), &metrics.location);
        GlyphInfo {
            id: Some(GlyphId::NOTDEF),
            advance_width_unscaled: glyph_metrics
                .advance_width(GlyphId::NOTDEF)
                .unwrap_or_default()
                .into(),
        }
    }

    #[inline(always)]
    pub fn styled_metrics(
        &self,
        pixels_per_point: f32,
        font_size: f32,
        coords: &VariationCoords,
    ) -> StyledMetrics {
        let pt_scale_factor = self.font.px_scale_factor(font_size * self.tweak.scale);
        let font_data = self.font.borrow_dependent();
        let ascent = (font_data.metrics.ascent * pt_scale_factor).round_ui();
        let descent = (font_data.metrics.descent * pt_scale_factor).round_ui();
        let line_gap = (font_data.metrics.leading * pt_scale_factor).round_ui();

        let scale = font_size * self.tweak.scale * pixels_per_point;
        let px_scale_factor = self.font.px_scale_factor(scale);

        let y_offset_in_points = ((font_size * self.tweak.scale * self.tweak.y_offset_factor)
            + self.tweak.y_offset)
            .round_ui();

        let axes = font_data.skrifa.axes();
        // Override the default coordinates with ones specified via FontTweak, then the ones specified directly via the
        // argument (probably from TextFormat).
        let settings = core::iter::chain(self.tweak.coords.as_ref(), coords.as_ref());
        let location = axes.location(settings);
        let location_hash = LocationHash::new(&location);

        StyledMetrics {
            pixels_per_point,
            px_scale_factor,
            scale,
            y_offset_in_points,
            ascent,
            row_height: ascent - descent + line_gap,
            location,
            location_hash,
        }
    }

    pub(crate) fn tweak(&self) -> &FontTweak {
        &self.tweak
    }

    pub(crate) fn shaper_font(&self) -> &harfrust::Font {
        &self.shaper_font
    }

    /// Whether to render this face at up to four sub-pixel offsets.
    #[inline]
    pub(crate) fn subpixel_binning(&self) -> bool {
        self.subpixel_binning
    }

    /// Will this glyph be rendered as a color bitmap or `COLR` glyph, e.g. a color emoji?
    pub(crate) fn is_color_glyph(&self, metrics: &StyledMetrics, glyph_id: GlyphId) -> bool {
        core::cfg_select! {
            feature = "color_fonts" => self
                .font
                .has_color_glyph(glyph_id, skrifa::instance::Size::new(metrics.scale)),
            _ => {
                let _ = (self, metrics, glyph_id);
                false
            }
        }
    }

    /// Render a glyph to a bitmap: a color glyph if the font has one, else the outline as coverage.
    ///
    /// With a `subpixel_order`, an outline's coverage is per color channel: see [`lcd_coverage`].
    ///
    /// Not cached: see [`crate::text::glyph_atlas::GlyphAtlas::allocate_outline`].
    pub(crate) fn rasterize_glyph(
        &mut self,
        metrics: &StyledMetrics,
        glyph_id: GlyphId,
        bin: SubpixelBin,
        subpixel_order: Option<SubpixelOrder>,
    ) -> Option<GlyphBitmap> {
        let hinting_target = self.tweak.hinting_target.into();
        self.font
            .rasterize_glyph(metrics, glyph_id, bin, hinting_target, subpixel_order)
    }
}

/// Fill `path` in white into a `width × height` pixmap whose top left is at `(left, top)`,
/// scaled by `scale_x` horizontally.
fn fill_path(
    path: &kurbo::BezPath,
    left: f64,
    top: f64,
    scale_x: u16,
    width: u16,
    height: u16,
) -> vello_cpu::Pixmap {
    let mut ctx = vello_cpu::RenderContext::new_with(width, height, render_settings());
    ctx.set_transform(
        kurbo::Affine::scale_non_uniform(scale_x as f64, 1.0)
            * kurbo::Affine::translate((-left, -top)),
    );
    ctx.set_paint(color::OpaqueColor::<color::Srgb>::WHITE);
    ctx.fill_path(path);
    let mut dest = vello_cpu::Pixmap::new(width, height);
    let mut resources = vello_cpu::Resources::new();
    ctx.flush();
    ctx.render(&mut dest, &mut resources);
    dest
}

/// The default LCD filter of `FreeType` (`FT_LCD_FILTER_DEFAULT`), in 256ths.
const LCD_FILTER: [u32; 5] = [8, 77, 86, 77, 8];

/// Subpixel coverage from a glyph filled at three samples per pixel.
///
/// Each sample is smoothed with [`LCD_FILTER`], and each pixel's three samples become its red,
/// green and blue coverage (in `order`). Alpha is the smallest of the three: a premultiplied
/// color never has a channel above its alpha, so that's how a renderer tells these texels from
/// color glyphs (emoji) in the same atlas.
fn lcd_coverage(rgba: &[u8], width: usize, order: SubpixelOrder) -> Vec<Color32> {
    let samples = 3 * width;
    let coverage: Vec<u32> = rgba.chunks_exact(4).map(|px| px[3] as u32).collect();
    let mut texels = Vec::with_capacity(coverage.len() / 3);
    for row in coverage.chunks_exact(samples) {
        let filtered = |i: usize| -> u8 {
            let sum: u32 = LCD_FILTER
                .iter()
                .enumerate()
                .map(|(k, weight)| {
                    (i + k)
                        .checked_sub(2)
                        .and_then(|j| row.get(j))
                        .map_or(0, |c| c * weight)
                })
                .sum();
            // At most 255: the weights add up to 256.
            ((sum + 128) / 256) as u8
        };
        for x in 0..width {
            let (r, g, b) = (filtered(3 * x), filtered(3 * x + 1), filtered(3 * x + 2));
            let (r, b) = match order {
                SubpixelOrder::Rgb => (r, b),
                SubpixelOrder::Bgr => (b, r),
            };
            texels.push(Color32::from_rgba_premultiplied(r, g, b, r.min(g).min(b)));
        }
    }
    texels
}

/// Positioning info for a single glyph, ready for atlas allocation.
#[derive(Clone, Copy, Debug)]
pub(crate) struct ShapedGlyph {
    pub glyph_id: GlyphId,

    /// Horizontal position of the glyph origin, in physical pixels.
    pub h_pos: f32,

    /// CJK glyphs skip subpixel positioning to save atlas space.
    pub is_cjk: bool,
}

/// Rasterize glyphs on the calling thread.
///
/// If another crate enables the `multithreading` feature of `vello_cpu`,
/// [`vello_cpu::RenderContext::new`] creates a new thread pool for every glyph,
/// which is very slow.
fn render_settings() -> vello_cpu::RenderSettings {
    vello_cpu::RenderSettings {
        num_threads: 0,
        ..Default::default()
    }
}

/// Is this embedded bitmap a color image?
///
/// Only PNG and BGRA data carry color. A [`skrifa::bitmap::BitmapData::Mask`] is a 1-8 bit
/// alpha mask (`EBDT`, or low bit depth `CBDT`) that has to be tinted with the text color.
#[cfg(feature = "color_fonts")]
fn is_color_bitmap(data: &skrifa::bitmap::BitmapData<'_>) -> bool {
    !matches!(data, skrifa::bitmap::BitmapData::Mask(_))
}

#[cfg(test)]
mod tests {
    use skrifa::instance::{LocationRef, NormalizedCoord};

    use super::{SubpixelOrder, lcd_coverage, same_location};

    #[test]
    fn default_location_with_and_without_coordinates_is_the_same() {
        let zero = [NormalizedCoord::ZERO, NormalizedCoord::ZERO];
        let bold = [NormalizedCoord::from_f32(0.5), NormalizedCoord::ZERO];
        assert!(same_location(
            LocationRef::new(&[]),
            LocationRef::new(&zero)
        ));
        assert!(same_location(
            LocationRef::new(&bold),
            LocationRef::new(&bold)
        ));
        assert!(!same_location(
            LocationRef::new(&[]),
            LocationRef::new(&bold)
        ));
    }

    /// A tiny TrueType font whose only glyph, `A`, has a square outline plus a
    /// 1-bit `EBDT` bitmap strike at 8 ppem (like the small-size strikes in MS Gothic).
    /// Built with fontTools (`FontBuilder` + an `EBLC`/`EBDT` fragment, bitmap format 1).
    #[cfg(feature = "color_fonts")]
    const EBDT_MASK_FONT: &[u8] = &[
        0x00, 0x01, 0x00, 0x00, 0x00, 0x0c, 0x00, 0x80, 0x00, 0x03, 0x00, 0x40, 0x45, 0x42, 0x44,
        0x54, 0x91, 0x8b, 0x04, 0x09, 0x00, 0x00, 0x02, 0xa0, 0x00, 0x00, 0x00, 0x11, 0x45, 0x42,
        0x4c, 0x43, 0x18, 0x0b, 0x11, 0x6f, 0x00, 0x00, 0x02, 0xb4, 0x00, 0x00, 0x00, 0x50, 0x4f,
        0x53, 0x2f, 0x32, 0x41, 0x38, 0x41, 0xdd, 0x00, 0x00, 0x01, 0x48, 0x00, 0x00, 0x00, 0x60,
        0x63, 0x6d, 0x61, 0x70, 0x00, 0x0c, 0x00, 0x94, 0x00, 0x00, 0x01, 0xb0, 0x00, 0x00, 0x00,
        0x34, 0x67, 0x6c, 0x79, 0x66, 0x5b, 0xd1, 0x56, 0xce, 0x00, 0x00, 0x01, 0xec, 0x00, 0x00,
        0x00, 0x1a, 0x68, 0x65, 0x61, 0x64, 0x30, 0x4a, 0x03, 0xce, 0x00, 0x00, 0x00, 0xcc, 0x00,
        0x00, 0x00, 0x36, 0x68, 0x68, 0x65, 0x61, 0x05, 0xde, 0x02, 0x5b, 0x00, 0x00, 0x01, 0x04,
        0x00, 0x00, 0x00, 0x24, 0x68, 0x6d, 0x74, 0x78, 0x04, 0xb0, 0x00, 0x64, 0x00, 0x00, 0x01,
        0xa8, 0x00, 0x00, 0x00, 0x08, 0x6c, 0x6f, 0x63, 0x61, 0x00, 0x0d, 0x00, 0x00, 0x00, 0x00,
        0x01, 0xe4, 0x00, 0x00, 0x00, 0x06, 0x6d, 0x61, 0x78, 0x70, 0x00, 0x04, 0x00, 0x06, 0x00,
        0x00, 0x01, 0x28, 0x00, 0x00, 0x00, 0x20, 0x6e, 0x61, 0x6d, 0x65, 0xdb, 0x55, 0x75, 0x45,
        0x00, 0x00, 0x02, 0x08, 0x00, 0x00, 0x00, 0x6f, 0x70, 0x6f, 0x73, 0x74, 0x00, 0x28, 0x00,
        0x00, 0x00, 0x00, 0x02, 0x78, 0x00, 0x00, 0x00, 0x26, 0x00, 0x01, 0x00, 0x00, 0x00, 0x01,
        0x00, 0x00, 0x60, 0xed, 0xaf, 0xee, 0x5f, 0x0f, 0x3c, 0xf5, 0x00, 0x03, 0x03, 0xe8, 0x00,
        0x00, 0x00, 0x00, 0xe7, 0x3b, 0xe0, 0x19, 0x00, 0x00, 0x00, 0x00, 0xe7, 0x3b, 0xe0, 0x19,
        0x00, 0x64, 0x00, 0x00, 0x02, 0x58, 0x02, 0xbc, 0x00, 0x00, 0x00, 0x03, 0x00, 0x02, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x03, 0x20, 0xff, 0x38, 0x00, 0x00,
        0x02, 0xbc, 0x00, 0x64, 0x00, 0x64, 0x02, 0x58, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x01, 0x00, 0x00,
        0x00, 0x02, 0x00, 0x04, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x03,
        0x02, 0x58, 0x01, 0x90, 0x00, 0x05, 0x00, 0x04, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x3f, 0x3f, 0x3f, 0x3f,
        0x00, 0x00, 0x00, 0x41, 0x00, 0x41, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x20, 0x00, 0x00, 0x01, 0xf4, 0x00, 0x00, 0x02, 0xbc, 0x00, 0x64, 0x00, 0x00, 0x00,
        0x02, 0x00, 0x00, 0x00, 0x03, 0x00, 0x00, 0x00, 0x14, 0x00, 0x03, 0x00, 0x01, 0x00, 0x00,
        0x00, 0x14, 0x00, 0x04, 0x00, 0x20, 0x00, 0x00, 0x00, 0x04, 0x00, 0x04, 0x00, 0x01, 0x00,
        0x00, 0x00, 0x41, 0xff, 0xff, 0x00, 0x00, 0x00, 0x41, 0xff, 0xff, 0xff, 0xc0, 0x00, 0x01,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0d, 0x00, 0x00, 0x00, 0x01, 0x00,
        0x64, 0x00, 0x00, 0x02, 0x58, 0x02, 0xbc, 0x00, 0x03, 0x00, 0x00, 0x33, 0x11, 0x21, 0x11,
        0x64, 0x01, 0xf4, 0x02, 0xbc, 0xfd, 0x44, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x04, 0x00,
        0x36, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x0c, 0x00, 0x00, 0x00, 0x01,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x07, 0x00, 0x0c, 0x00, 0x03, 0x00, 0x01, 0x04,
        0x09, 0x00, 0x01, 0x00, 0x18, 0x00, 0x13, 0x00, 0x03, 0x00, 0x01, 0x04, 0x09, 0x00, 0x02,
        0x00, 0x0e, 0x00, 0x2b, 0x45, 0x62, 0x64, 0x74, 0x4d, 0x61, 0x73, 0x6b, 0x54, 0x65, 0x73,
        0x74, 0x52, 0x65, 0x67, 0x75, 0x6c, 0x61, 0x72, 0x00, 0x45, 0x00, 0x62, 0x00, 0x64, 0x00,
        0x74, 0x00, 0x4d, 0x00, 0x61, 0x00, 0x73, 0x00, 0x6b, 0x00, 0x54, 0x00, 0x65, 0x00, 0x73,
        0x00, 0x74, 0x00, 0x52, 0x00, 0x65, 0x00, 0x67, 0x00, 0x75, 0x00, 0x6c, 0x00, 0x61, 0x00,
        0x72, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x24, 0x00, 0x00, 0x00, 0x02, 0x00,
        0x00, 0x08, 0x08, 0x01, 0x07, 0x08, 0xff, 0x81, 0x81, 0x81, 0x81, 0x81, 0x81, 0xff, 0x00,
        0x00, 0x00, 0x00, 0x02, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x38, 0x00,
        0x00, 0x00, 0x18, 0x00, 0x00, 0x00, 0x01, 0x00, 0x00, 0x00, 0x00, 0x07, 0xff, 0x08, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x07, 0xff, 0x08, 0x00, 0x00, 0x00, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x01, 0x00, 0x01, 0x08, 0x08, 0x01, 0x01, 0x00, 0x01,
        0x00, 0x01, 0x00, 0x00, 0x00, 0x08, 0x00, 0x01, 0x00, 0x01, 0x00, 0x00, 0x00, 0x04, 0x00,
        0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x0d,
    ];

    /// Regression test for <https://github.com/emilk/egui/issues/9011>:
    /// a monochrome `EBDT` bitmap must be tinted with the text color like an outline glyph.
    #[cfg(feature = "color_fonts")]
    #[test]
    fn monochrome_bitmap_glyphs_are_not_color_glyphs() {
        use alloc::sync::Arc;

        use ecolor::Color32;

        use crate::text::{FontData, FontDefinitions, FontFamily, FontId, Fonts, TextOptions};

        let mut definitions = FontDefinitions::empty();
        definitions.font_data.insert(
            "ebdt-mask".to_owned(),
            Arc::new(FontData::from_static(EBDT_MASK_FONT)),
        );
        definitions
            .families
            .insert(FontFamily::Proportional, vec!["ebdt-mask".to_owned()]);

        let mut fonts = Fonts::new(TextOptions::default(), definitions);
        for size in [8.0, 14.0] {
            let galley = fonts.with_pixels_per_point(1.0).layout_no_wrap(
                "A".to_owned(),
                FontId::proportional(size),
                Color32::BLACK,
            );
            let glyph = galley.rows[0].row.glyphs[0];
            assert!(!glyph.uv_rect.is_nothing(), "glyph should be rendered");
            assert!(
                !glyph.is_color,
                "a 1-bit EBDT bitmap must be tinted with the text color (size {size})"
            );
        }
    }

    /// One row of samples, three per pixel, as RGBA bytes with the coverage in alpha.
    fn row(coverage: &[u8]) -> Vec<u8> {
        coverage.iter().flat_map(|&c| [c, c, c, c]).collect()
    }

    #[test]
    fn lcd_coverage_marks_its_texels() {
        // A stem covering pixel 2 and the last sample of pixel 1.
        let samples = row(&[0, 0, 0, 0, 0, 255, 255, 255, 255, 0, 0, 0, 0, 0, 0]);
        let texels = lcd_coverage(&samples, 5, SubpixelOrder::Rgb);
        assert_eq!(texels.len(), 5);
        for texel in &texels {
            let [r, g, b, a] = texel.to_array();
            assert_eq!(a, r.min(g).min(b), "alpha is the smallest channel");
        }
        // The left edge is bluish (more coverage toward the stem), the right edge reddish.
        let [r, _, b, a] = texels[1].to_array();
        assert!(r < b && a < b, "{:?}", texels[1]);
        let [r, _, b, _] = texels[3].to_array();
        assert!(b < r, "{:?}", texels[3]);
        // Empty pixels stay empty.
        assert_eq!(texels[0].to_array(), [0, 0, 0, 0]);
    }

    #[test]
    fn lcd_coverage_bgr_mirrors_rgb() {
        let samples = row(&[0, 30, 90, 200, 255, 255, 120, 40, 0]);
        let rgb = lcd_coverage(&samples, 3, SubpixelOrder::Rgb);
        let bgr = lcd_coverage(&samples, 3, SubpixelOrder::Bgr);
        for (rgb, bgr) in core::iter::zip(&rgb, &bgr) {
            let [r, g, b, a] = rgb.to_array();
            assert_eq!(bgr.to_array(), [b, g, r, a]);
        }
    }

    #[test]
    fn lcd_coverage_of_a_filled_row_is_full() {
        let texels = lcd_coverage(&row(&[255; 15]), 5, SubpixelOrder::Rgb);
        // Away from the row's ends, where the filter reaches past it.
        assert_eq!(texels[2].to_array(), [255, 255, 255, 255]);
    }
}
