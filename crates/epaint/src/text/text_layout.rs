#![expect(clippy::unwrap_used)] // TODO(emilk): remove unwraps

use alloc::sync::Arc;
use core::{iter, ops::Range};

use emath::{Align, GuiRounding as _, NumExt as _, Pos2, Rect, Vec2, pos2, vec2};

use crate::{
    Color32, CornerRadius, MarginF32, Mesh, RoundedRect, Stroke, Vertex,
    stroke::PathStroke,
    tessellator::Path,
    text::{
        ByteIndex, ByteRange, FontPriority,
        face_store::FontFaceKey,
        fonts::FontsImpl,
        styled_metrics::StyledMetrics,
        unicode::{is_breaking_space, is_cjk, is_cjk_break_allowed, is_combining_mark},
    },
};

use super::{
    ByteRangeExt as _, Galley, Glyph, LayoutJob, LayoutSection, PlacedRow, Row, RowVisuals,
    TextDirection, TextFormat, VariationCoords,
    family::FamilyKey,
    font_face::{ClusterGlyph, FontFace, GlyphInfo, ShapedCluster, ShapedGlyph},
    glyph_atlas::{GlyphAllocation, OutlineGlyph, RasterGlyphAllocation},
};

// ----------------------------------------------------------------------------

/// Represents GUI scale and convenience methods for rounding to pixels.
#[derive(Clone, Copy)]
struct PointScale {
    pub pixels_per_point: f32,
}

impl PointScale {
    #[inline(always)]
    pub fn new(pixels_per_point: f32) -> Self {
        Self { pixels_per_point }
    }

    #[inline(always)]
    pub fn pixels_per_point(&self) -> f32 {
        self.pixels_per_point
    }

    #[inline(always)]
    pub fn round_to_pixel(&self, point: f32) -> f32 {
        (point * self.pixels_per_point).round() / self.pixels_per_point
    }

    #[inline(always)]
    pub fn floor_to_pixel(&self, point: f32) -> f32 {
        (point * self.pixels_per_point).floor() / self.pixels_per_point
    }
}

// ----------------------------------------------------------------------------

/// Temporary storage before line-wrapping.
#[derive(Clone)]
struct Paragraph {
    /// Start of the next glyph to be added. In screen-space / physical pixels.
    pub cursor_x_px: f32,

    /// This is included in case there are no glyphs
    pub section_index_at_start: u32,

    pub glyphs: Vec<Glyph>,

    /// In case of an empty paragraph ("\n"), use this as height.
    pub empty_paragraph_height: f32,

    /// Where the rows that the paragraph wraps onto start, in points.
    ///
    /// See [`LayoutSection::wrap_indent`].
    pub wrap_indent: f32,
}

impl Paragraph {
    pub fn from_section_index(section_index_at_start: u32) -> Self {
        Self {
            cursor_x_px: 0.0,
            section_index_at_start,
            glyphs: vec![],
            empty_paragraph_height: 0.0,
            wrap_indent: 0.0,
        }
    }
}

/// Layout text into a [`Galley`].
///
/// In most cases you should use [`crate::FontsView::layout_job`] instead
/// since that memoizes the input, making subsequent layouting of the same text much faster.
pub(crate) fn layout(fonts: &mut FontsImpl, pixels_per_point: f32, job: Arc<LayoutJob>) -> Galley {
    profiling::function_scope!();

    job.debug_sanity_check();

    if job.wrap.max_rows == 0 {
        // Early-out: no text
        return Galley {
            job,
            rows: Default::default(),
            rect: Rect::ZERO,
            mesh_bounds: Rect::NOTHING,
            num_vertices: 0,
            num_indices: 0,
            pixels_per_point,
            elided: true,
            intrinsic_size: Vec2::ZERO,
        };
    }

    // For most of this we ignore the y coordinate:

    let bidi_levels = bidi_levels(&job.text, job.direction);

    let mut paragraphs = vec![Paragraph::from_section_index(0)];
    {
        let mut shape_buffer = fonts.take_shape_buffer();
        for section_index in 0..job.sections.len() {
            layout_section(
                fonts,
                &mut shape_buffer,
                pixels_per_point,
                &job,
                section_index as u32,
                bidi_levels.as_deref(),
                &mut paragraphs,
            );
        }
        fonts.return_shape_buffer(shape_buffer);
    }

    let point_scale = PointScale::new(pixels_per_point);

    let intrinsic_size = calculate_intrinsic_size(point_scale, &job, &paragraphs);

    let mut elided = false;
    let mut rows = rows_from_paragraphs(paragraphs, &job, pixels_per_point, &mut elided);
    if elided && let Some(last_placed) = rows.last_mut() {
        let last_row = Arc::make_mut(&mut last_placed.row);
        replace_last_glyph_with_overflow_character(fonts, pixels_per_point, &job, last_row);
        if let Some(last) = last_row.glyphs.last() {
            last_row.size.x = last.max_x();
        }
    }

    // Up to here every glyph sits at its logical position. Now place
    // right-to-left text where a reader expects it:
    if bidi_levels.is_some() {
        for placed_row in &mut rows {
            if placed_row.row.glyphs.iter().any(Glyph::is_rtl) {
                reorder_row_visually(point_scale, Arc::make_mut(&mut placed_row.row));
            }
        }
    }

    let justify = job.justify && job.wrap.max_width.is_finite();

    if justify || job.halign != Align::LEFT {
        let num_rows = rows.len();
        for (i, placed_row) in rows.iter_mut().enumerate() {
            let is_last_row = i + 1 == num_rows;
            let justify_row = justify && !placed_row.ends_with_newline && !is_last_row;
            halign_and_justify_row(
                point_scale,
                placed_row,
                job.halign,
                job.wrap.max_width,
                justify_row,
                job.keep_trailing_whitespace,
            );
        }
    }

    // Calculate the Y positions and tessellate the text:
    galley_from_rows(point_scale, job, rows, elided, intrinsic_size)
}

/// Shared context for emitting shaped glyphs into a [`Paragraph`].
struct ShapingContext {
    /// The family of the section being shaped.
    family: FamilyKey,
    pixels_per_point: f32,
    font_size: f32,
    line_height: f32,
    extra_letter_spacing: f32,
    section_index: u32,
    font_metrics: StyledMetrics,
    is_first_glyph_in_section: bool,

    /// Bidi embedding level of the run being emitted.
    bidi_level: u8,
}

impl ShapingContext {
    fn glyph(
        &self,
        chr: char,
        physical_x: i32,
        advance_width_px: f32,
        face_metrics: &StyledMetrics,
        alloc: GlyphAllocation,
    ) -> Glyph {
        let GlyphAllocation { uv_rect, is_color } = alloc;
        Glyph {
            chr,
            pos: pos2(physical_x as f32 / self.pixels_per_point, f32::NAN),
            advance_width: advance_width_px / self.pixels_per_point,
            line_height: self.line_height,
            font_face_height: face_metrics.row_height,
            font_face_ascent: face_metrics.ascent,
            font_height: self.font_metrics.row_height,
            font_ascent: self.font_metrics.ascent,
            uv_rect,
            is_color,
            bidi_level: self.bidi_level,
            section_index: self.section_index,
            first_vertex: 0,
        }
    }
}

/// Produced by [`segment_into_runs`] for text shaping.
#[derive(Debug)]
struct TextRun {
    /// Which font face should shape this run.
    ///
    /// Ignored if `raster` is set.
    font_key: FontFaceKey,

    /// Byte range within the section text.
    byte_range: ByteRange,

    /// Bidi embedding level (UAX #9) shared by every char in the run.
    /// Odd means right-to-left.
    bidi_level: u8,

    /// Set if a priority [`GlyphRasterizer`](crate::text::GlyphRasterizer) rendered this run.
    ///
    /// Such a run is exactly one grapheme cluster, and is not shaped.
    raster: Option<RasterGlyphAllocation>,
}

/// Emit shaped glyphs from a [`harfrust::Buffer`] into a [`Paragraph`].
///
/// Every character gets exactly one [`Glyph`] (`glyphs.len() == char_count`),
/// an invariant all cursor and selection code relies on, whatever the shaper did:
///
/// * a cluster with fewer glyphs than characters (flag emojis, ligatures) gets
///   zero-width "continuation" glyphs for the extra characters;
/// * a cluster with more glyphs than characters (a letter the font composes
///   from a base and marks) is drawn as one bitmap, see [`emit_cluster_bitmap`].
///
/// The glyphs are emitted in _logical_ order with increasing x, whatever the
/// run's direction; a right-to-left row is put in visual order later, by
/// [`reorder_row_visually`], once the rows are known.
fn layout_shaped_run(
    fonts: &mut FontsImpl,
    run: &TextRun,
    run_text: &str,
    glyph_buffer: &harfrust::Buffer,
    face_metrics: &StyledMetrics,
    ctx: &mut ShapingContext,
    paragraph: &mut Paragraph,
) {
    let shaped = ShapedRun {
        run,
        text: run_text,
        face_metrics,
        infos: glyph_buffer.glyph_infos(),
        positions: glyph_buffer.glyph_positions(),
    };

    let mut clusters = logical_clusters(shaped.infos, run.bidi_level % 2 == 1).peekable();
    while let Some(glyph_range) = clusters.next() {
        let byte_range = shaped.cluster_bytes(&glyph_range, clusters.peek());
        let char_count = run_text
            .get(byte_range.clone())
            .map_or(0, |cluster_text| cluster_text.chars().count());

        // Apply extra_letter_spacing only at cluster boundaries,
        // never between glyphs within the same cluster (e.g. base + mark).
        if !ctx.is_first_glyph_in_section {
            paragraph.cursor_x_px += ctx.extra_letter_spacing * ctx.pixels_per_point;
        }
        ctx.is_first_glyph_in_section = false;

        let as_one_bitmap = if char_count < glyph_range.len() {
            emit_cluster_bitmap(fonts, &shaped, glyph_range.clone(), ctx, paragraph)
        } else {
            None
        };
        let emitted = as_one_bitmap.unwrap_or_else(|| {
            emit_cluster_glyphs(fonts, &shaped, glyph_range, &byte_range, ctx, paragraph)
        });

        emit_continuation_glyphs(ctx, paragraph, run_text, byte_range, emitted, face_metrics);
    }
}

/// A shaped run being emitted: what every glyph in it shares.
#[derive(Clone, Copy)]
struct ShapedRun<'a> {
    run: &'a TextRun,

    /// The run's text; [`harfrust::GlyphInfo::cluster`] is a byte offset into it.
    text: &'a str,

    face_metrics: &'a StyledMetrics,
    infos: &'a [harfrust::GlyphInfo],
    positions: &'a [harfrust::GlyphPosition],
}

impl ShapedRun<'_> {
    /// The bytes of the cluster shaped into `glyph_range`,
    /// given the cluster after it in logical order (if any).
    fn cluster_bytes(
        &self,
        glyph_range: &Range<usize>,
        next: Option<&Range<usize>>,
    ) -> Range<usize> {
        let start = self.infos[glyph_range.start].cluster as usize;
        let end = next.map_or(self.text.len(), |next| {
            self.infos[next.start].cluster as usize
        });
        start..end
    }

    /// The first character of the cluster starting at byte `cluster`.
    fn char_at(&self, cluster: u32) -> char {
        self.text
            .get(cluster as usize..)
            .and_then(|s| s.chars().next())
            .unwrap_or('\u{FFFD}') // Unicode Replacement Character
    }
}

/// Emit a cluster that has more glyphs than characters as one glyph carrying one bitmap.
///
/// Some fonts compose a letter from a base glyph and mark glyphs (Hack's `ǻ`,
/// Noto Naskh Arabic's `ب`), so one character shapes to several glyphs. Emitting
/// one [`Glyph`] per shaped glyph would break `glyphs.len() == char_count`, so
/// the cluster is rendered into one atlas entry ([`FontsImpl::allocate_cluster`])
/// carried by its first character, with the cluster's whole advance.
///
/// `None` if the cluster cannot be drawn that way (a `.notdef` or a color glyph
/// in it); the caller then falls back to one glyph per shaped glyph.
fn emit_cluster_bitmap(
    fonts: &mut FontsImpl,
    shaped: &ShapedRun<'_>,
    glyph_range: Range<usize>,
    ctx: &ShapingContext,
    paragraph: &mut Paragraph,
) -> Option<usize> {
    let px_scale = shaped.face_metrics.px_scale_factor;
    let chr = shaped.char_at(shaped.infos[glyph_range.start].cluster);

    let mut advance_px = 0.0;
    let mut glyphs = Vec::with_capacity(glyph_range.len());
    for (info, pos) in shaped.infos[glyph_range.clone()]
        .iter()
        .zip(&shaped.positions[glyph_range])
    {
        let glyph_id = skrifa::GlyphId::new(info.glyph_id);
        if glyph_id == skrifa::GlyphId::NOTDEF {
            return None;
        }
        glyphs.push(ClusterGlyph {
            glyph_id,
            offset_px: vec2(
                advance_px + pos.x_offset as f32 * px_scale,
                -(pos.y_offset as f32 * px_scale), // harfrust Y+ up → screen Y+ down
            ),
        });
        advance_px += pos.x_advance as f32 * px_scale;
    }

    let OutlineGlyph { allocation, x_px } = fonts.allocate_cluster(
        shaped.run.font_key,
        shaped.face_metrics,
        &ShapedCluster {
            glyphs: &glyphs,
            h_pos: paragraph.cursor_x_px,
            is_cjk: is_cjk(chr),
        },
    )?;

    paragraph.cursor_x_px += advance_px;
    paragraph
        .glyphs
        .push(ctx.glyph(chr, x_px, advance_px, shaped.face_metrics, allocation));
    Some(1)
}

/// Emit one [`Glyph`] per shaped glyph of a cluster, and return how many that was.
///
/// Fewer than the cluster's glyphs when the shaper could not map a character:
/// its combining marks and repeated `.notdef` glyphs are dropped.
fn emit_cluster_glyphs(
    fonts: &mut FontsImpl,
    shaped: &ShapedRun<'_>,
    glyph_range: Range<usize>,
    cluster_bytes: &Range<usize>,
    ctx: &ShapingContext,
    paragraph: &mut Paragraph,
) -> usize {
    let ShapedRun {
        run,
        text: run_text,
        face_metrics,
        infos,
        positions,
    } = *shaped;
    let px_scale = face_metrics.px_scale_factor;
    let mut emitted = 0;

    // All glyphs of a cluster share the same `cluster` byte offset.
    // Assign the cluster's characters to its glyphs in order, so that a
    // base letter and its marks each keep their own character
    // (`Row::text` and the accessibility tree depend on this).
    let mut cluster_chars = run_text.get(cluster_bytes.clone()).unwrap_or("").chars();

    // Harfrust lists the glyphs of a right-to-left cluster in visual order,
    // so the combining marks come before their base glyph. Emit the cluster in
    // logical order (base first, marks after it) so that each character keeps
    // its own advance and cursor geometry stays correct:
    let rtl = run.bidi_level % 2 == 1;
    let rtl_marks_cluster = rtl
        && 1 < glyph_range.len()
        && positions[glyph_range.start..glyph_range.end - 1]
            .iter()
            .all(|pos| pos.x_advance == 0)
        && positions[glyph_range.end - 1].x_advance != 0;
    let cluster_origin_px = paragraph.cursor_x_px;

    for step in 0..glyph_range.len() {
        let idx = if rtl_marks_cluster {
            glyph_range.end - 1 - step
        } else {
            glyph_range.start + step
        };
        let first_in_cluster = if rtl_marks_cluster {
            step == 0
        } else {
            idx == glyph_range.start
        };
        let (info, pos) = (&infos[idx], &positions[idx]);
        let glyph_id = skrifa::GlyphId::new(info.glyph_id);
        let cluster = info.cluster;
        let mut advance_width_px = pos.x_advance as f32 * px_scale;
        let x_offset_px = pos.x_offset as f32 * px_scale;
        let y_offset_px = -(pos.y_offset as f32 * px_scale); // harfrust Y+ up → screen Y+ down

        // The glyphs of a cluster correspond, in order, to its characters:
        let chr = cluster_chars.next().unwrap_or('\u{FFFD}');

        // Tab is a layout concept, not a glyph — the shaper doesn't know about tab stops.
        // Override the advance width using the font's configured tab size.
        if chr == '\t' {
            let tweak = fonts.face(run.font_key).map(|face| face.tweak());
            let tab_size = tweak.map_or(4.0, |t| t.tab_size);
            let (_, space_info) = fonts.glyph_info(ctx.family, ' ', face_metrics);
            let space_width_px = space_info.advance_width_unscaled.0 * px_scale;
            advance_width_px = tab_size * space_width_px;
        }

        // Thin space (U+2009) and narrow no-break space (U+202F):
        // override the shaper's advance width with the configured fraction of a space.
        if chr == '\u{2009}' || chr == '\u{202F}' {
            let tweak = fonts.face(run.font_key).map(|face| face.tweak());
            let thin_space_width = tweak.map_or(0.5, |t| t.thin_space_width);
            let (_, space_info) = fonts.glyph_info(ctx.family, ' ', face_metrics);
            let space_width_px = space_info.advance_width_unscaled.0 * px_scale;
            advance_width_px = thin_space_width * space_width_px;
        }

        let glyph = if glyph_id == skrifa::GlyphId::NOTDEF {
            // The shaper couldn't map this character. Drop combining marks and duplicate
            // NOTDEF glyphs within the same cluster. The first base character is rasterized,
            // or rendered as the `.notdef` glyph ("tofu") if no rasterizer can handle the cluster.
            if is_combining_mark(chr) || !first_in_cluster {
                continue;
            }

            let cluster_text = run_text
                .get(cluster as usize..)
                .and_then(|text| {
                    unicode_segmentation::UnicodeSegmentation::graphemes(text, true).next()
                })
                .unwrap_or_default();

            if let Some(raster) = fonts.rasterize_cluster(
                FontPriority::Lowest,
                ctx.family,
                cluster_text,
                ctx.pixels_per_point,
                ctx.font_size,
            ) {
                raster_glyph(ctx, paragraph, chr, &raster, face_metrics)
            } else {
                // Use the fallback font face (not run.font_key which returned NOTDEF).
                let fallback_key = fonts.resolve_face(ctx.family, chr);
                let fallback_metrics = fonts
                    .face(fallback_key)
                    .map(|face| {
                        face.styled_metrics(
                            ctx.pixels_per_point,
                            ctx.font_size,
                            &Default::default(),
                        )
                    })
                    .unwrap_or_default();
                let (_, glyph_info) = fonts.glyph_info(ctx.family, chr, &fallback_metrics);

                // The shaper had no glyph, but the face may still resolve the character
                // (e.g. `\t` and thin spaces become a space with a custom advance).
                // Only a genuine `.notdef` is a missing glyph.
                if glyph_info.id == Some(skrifa::GlyphId::NOTDEF) {
                    fonts.on_missing_glyph(ctx.family, cluster_text);
                }
                let advance_width_px =
                    glyph_info.advance_width_unscaled.0 * fallback_metrics.px_scale_factor;
                let OutlineGlyph { allocation, x_px } = allocate_glyph_info(
                    fonts,
                    fallback_key,
                    &fallback_metrics,
                    glyph_info,
                    paragraph.cursor_x_px,
                    chr,
                );

                paragraph.cursor_x_px += advance_width_px;

                ctx.glyph(chr, x_px, advance_width_px, &fallback_metrics, allocation)
            }
        } else {
            let OutlineGlyph {
                allocation: mut glyph_alloc,
                x_px,
            } = fonts.allocate_glyph(
                run.font_key,
                face_metrics,
                &ShapedGlyph {
                    glyph_id,
                    h_pos: if rtl_marks_cluster {
                        // Marks are anchored at the start of their base cluster:
                        cluster_origin_px + x_offset_px
                    } else {
                        paragraph.cursor_x_px + x_offset_px
                    },
                    is_cjk: is_cjk(chr),
                },
            );

            // Apply shaper y_offset — this varies per glyph instance so it
            // is not part of the cached ShapedGlyph / GlyphAllocation.
            glyph_alloc.uv_rect.offset.y += y_offset_px / ctx.pixels_per_point;

            paragraph.cursor_x_px += advance_width_px;

            ctx.glyph(chr, x_px, advance_width_px, face_metrics, glyph_alloc)
        };
        paragraph.glyphs.push(glyph);
        emitted += 1;
    }

    emitted
}

/// Put `glyph_info` in the atlas, or nothing at all if it is invisible.
fn allocate_glyph_info(
    fonts: &mut FontsImpl,
    face_key: FontFaceKey,
    metrics: &StyledMetrics,
    glyph_info: GlyphInfo,
    h_pos_px: f32,
    chr: char,
) -> OutlineGlyph {
    let Some(glyph_id) = glyph_info.id else {
        return OutlineGlyph {
            allocation: GlyphAllocation::default(),
            x_px: h_pos_px.round() as i32,
        };
    };
    fonts.allocate_glyph(
        face_key,
        metrics,
        &ShapedGlyph {
            glyph_id,
            h_pos: h_pos_px,
            is_cjk: is_cjk(chr),
        },
    )
}

/// Emit one glyph for a rasterized cluster and advance the cursor.
fn raster_glyph(
    ctx: &ShapingContext,
    paragraph: &mut Paragraph,
    chr: char,
    raster: &RasterGlyphAllocation,
    face_metrics: &StyledMetrics,
) -> Glyph {
    let physical_x = paragraph.cursor_x_px.round() as i32;
    paragraph.cursor_x_px += raster.advance_px;
    ctx.glyph(
        chr,
        physical_x,
        raster.advance_px,
        face_metrics,
        raster.allocation,
    )
}

/// Emit the glyphs of a run that a [`GlyphRasterizer`](crate::text::GlyphRasterizer) rendered,
/// or that stands in for a cluster in a family without fonts (see [`FontsImpl::fontless_cluster`]).
///
/// The run is one grapheme cluster: its first char gets the bitmap,
/// and the rest zero-width continuation glyphs.
fn layout_raster_run(
    ctx: &mut ShapingContext,
    paragraph: &mut Paragraph,
    run_text: &str,
    raster: &RasterGlyphAllocation,
) {
    let Some(chr) = run_text.chars().next() else {
        return;
    };
    if !ctx.is_first_glyph_in_section {
        paragraph.cursor_x_px += ctx.extra_letter_spacing * ctx.pixels_per_point;
    }
    ctx.is_first_glyph_in_section = false;

    let face_metrics = ctx.font_metrics.clone();
    let glyph = raster_glyph(ctx, paragraph, chr, raster, &face_metrics);
    paragraph.glyphs.push(glyph);
    emit_continuation_glyphs(
        ctx,
        paragraph,
        run_text,
        0..run_text.len(),
        1,
        &face_metrics,
    );
}

/// Emit zero-width continuation glyphs when a cluster has more characters than
/// shaped glyphs.
///
/// This preserves the invariant `glyphs.len() == char_count` that all cursor
/// and text-selection code depends on. Continuation glyphs have
/// [`GlyphAllocation::default()`] so [`tessellate_glyphs`] skips them entirely.
fn emit_continuation_glyphs(
    ctx: &ShapingContext,
    paragraph: &mut Paragraph,
    run_text: &str,
    cluster_bytes: Range<usize>,
    cluster_glyph_count: usize,
    face_metrics: &StyledMetrics,
) {
    let Some(cluster_text) = run_text.get(cluster_bytes) else {
        return;
    };
    let char_count = cluster_text.chars().count();
    if char_count <= cluster_glyph_count {
        return;
    }

    let physical_x = paragraph.cursor_x_px.round() as i32;

    for chr in cluster_text.chars().skip(cluster_glyph_count) {
        paragraph.glyphs.push(ctx.glyph(
            chr,
            physical_x,
            0.0,
            face_metrics,
            GlyphAllocation::default(),
        ));
    }
}

// Ignores the Y coordinate.
fn layout_section(
    fonts: &mut FontsImpl,
    shape_buffer: &mut harfrust::Buffer,
    pixels_per_point: f32,
    job: &LayoutJob,
    section_index: u32,
    bidi_levels: Option<&[u8]>,
    out_paragraphs: &mut Vec<Paragraph>,
) {
    let section = &job.sections[section_index as usize];
    let LayoutSection {
        leading_space,
        wrap_indent,
        byte_range,
        format,
    } = section;

    let family = fonts.family_key(&format.font_id.family);
    let font_size = format.font_id.size;
    let font_metrics = fonts.family_metrics(family, pixels_per_point, font_size, &format.coords);
    let line_height = section
        .format
        .line_height
        .unwrap_or(font_metrics.row_height);
    let extra_letter_spacing = section.format.extra_letter_spacing;

    let mut paragraph = out_paragraphs.last_mut().unwrap();
    if paragraph.glyphs.is_empty() {
        paragraph.empty_paragraph_height = line_height;
        paragraph.wrap_indent = *wrap_indent;
    }
    paragraph.cursor_x_px +=
        (leading_space + format.background_margin.left as f32) * pixels_per_point;

    let section_text = &job.text[byte_range.as_usize()];
    let mut ctx = ShapingContext {
        family,
        pixels_per_point,
        font_size,
        line_height,
        extra_letter_spacing,
        section_index,
        font_metrics,
        is_first_glyph_in_section: paragraph.glyphs.is_empty(),
        bidi_level: 0,
    };
    let mut runs = Vec::new();

    // Byte offset of the current segment within `job.text`, to look up bidi levels:
    let mut segment_start = byte_range.start.0;

    // Process each paragraph segment (split on newlines — the shaper can't handle them).
    for (seg_idx, segment) in SplitOrWhole::new(section_text, job.break_on_newline).enumerate() {
        let segment_levels =
            bidi_levels.map(|levels| &levels[segment_start..segment_start + segment.len()]);
        segment_start += segment.len() + 1; // skip the `\n` we split on

        if 0 < seg_idx {
            paragraph = out_paragraphs.push_mut(Paragraph::from_section_index(section_index));
            paragraph.empty_paragraph_height = line_height;
            paragraph.wrap_indent = *wrap_indent;
            ctx.is_first_glyph_in_section = true;
        }

        if segment.is_empty() {
            continue;
        }

        segment_into_runs(fonts, &ctx, segment, segment_levels, &mut runs);

        let num_runs = runs.len();
        for (run_idx, run) in runs.iter().enumerate() {
            let run_text = &segment[run.byte_range.as_usize()];
            ctx.bidi_level = run.bidi_level;
            if let Some(raster) = &run.raster {
                layout_raster_run(&mut ctx, paragraph, run_text, raster);
                continue;
            }
            let Some(font_face) = fonts.face(run.font_key) else {
                debug_assert!(
                    false,
                    "`segment_into_runs` should have turned this fontless cluster into a raster run"
                );
                continue;
            };

            let face_metrics =
                font_face.styled_metrics(pixels_per_point, font_size, &format.coords);

            // Set buffer flags for paragraph boundary context.
            let mut flags = harfrust::BufferFlags::empty();
            if run_idx == 0 {
                flags |= harfrust::BufferFlags::BEGINNING_OF_TEXT;
            }
            if run_idx + 1 == num_runs {
                flags |= harfrust::BufferFlags::END_OF_TEXT;
            }

            shape_text(
                font_face,
                run_text,
                run.bidi_level % 2 == 1,
                &format.coords,
                shape_buffer,
                flags,
            );

            layout_shaped_run(
                fonts,
                run,
                run_text,
                shape_buffer,
                &face_metrics,
                &mut ctx,
                paragraph,
            );

            shape_buffer.clear();
        }
    }

    paragraph.cursor_x_px += format.background_margin.right as f32 * pixels_per_point;
}

/// Iterator that either splits on `'\n'` or yields the whole string once.
/// Avoids `Box<dyn Iterator>` and `Vec<&str>` allocation.
enum SplitOrWhole<'a> {
    Split(core::str::Split<'a, char>),
    Whole(iter::Once<&'a str>),
}

impl<'a> SplitOrWhole<'a> {
    fn new(text: &'a str, split: bool) -> Self {
        if split {
            Self::Split(text.split('\n'))
        } else {
            Self::Whole(iter::once(text))
        }
    }
}

impl<'a> Iterator for SplitOrWhole<'a> {
    type Item = &'a str;

    fn next(&mut self) -> Option<&'a str> {
        match self {
            Self::Split(iter) => iter.next(),
            Self::Whole(iter) => iter.next(),
        }
    }
}

/// Calculate the intrinsic size of the text.
///
/// The result is eventually passed to `Response::intrinsic_size`.
/// This works by calculating the size of each `Paragraph` (instead of each `Row`).
fn calculate_intrinsic_size(
    point_scale: PointScale,
    job: &LayoutJob,
    paragraphs: &[Paragraph],
) -> Vec2 {
    let mut intrinsic_size = Vec2::ZERO;
    for (idx, paragraph) in paragraphs.iter().enumerate() {
        // Use the precise cursor position instead of `last_glyph.max_x()`,
        // because glyph positions are pixel-snapped but the cursor tracks
        // the exact subpixel advance. This ensures that when two galleys are
        // placed side-by-side, the gap matches what it would be within a
        // single galley.
        let width = paragraph.cursor_x_px / point_scale.pixels_per_point;
        intrinsic_size.x = f32::max(intrinsic_size.x, width);

        let mut height = paragraph
            .glyphs
            .iter()
            .map(|g| g.line_height)
            .max_by(|a, b| a.partial_cmp(b).unwrap_or(core::cmp::Ordering::Equal))
            .unwrap_or(paragraph.empty_paragraph_height);
        if idx == 0 {
            height = f32::max(height, job.first_row_min_height);
        }
        intrinsic_size.y += point_scale.round_to_pixel(height);
    }
    intrinsic_size
}

// Ignores the Y coordinate.
fn rows_from_paragraphs(
    paragraphs: Vec<Paragraph>,
    job: &LayoutJob,
    pixels_per_point: f32,
    elided: &mut bool,
) -> Vec<PlacedRow> {
    let num_paragraphs = paragraphs.len();

    let mut rows = vec![];

    for (i, paragraph) in paragraphs.into_iter().enumerate() {
        if job.wrap.max_rows <= rows.len() {
            *elided = true;
            break;
        }

        let is_last_paragraph = (i + 1) == num_paragraphs;

        if paragraph.glyphs.is_empty() {
            rows.push(PlacedRow {
                pos: pos2(0.0, f32::NAN),
                row: Arc::new(Row {
                    section_index_at_start: paragraph.section_index_at_start,
                    glyphs: vec![],
                    visuals: Default::default(),
                    size: vec2(0.0, paragraph.empty_paragraph_height),
                }),
                ends_with_newline: !is_last_paragraph,
            });
        } else {
            // Use precise cursor position for width instead of pixel-snapped
            // `last_glyph.max_x()`, so that side-by-side galleys have the same
            // spacing as characters within a single galley.
            let paragraph_width = paragraph.cursor_x_px / pixels_per_point;
            if paragraph_width <= job.effective_wrap_width() {
                // Early-out optimization: the whole paragraph fits on one row.
                rows.push(PlacedRow {
                    pos: pos2(0.0, f32::NAN),
                    row: Arc::new(Row {
                        section_index_at_start: paragraph.section_index_at_start,
                        glyphs: paragraph.glyphs,
                        visuals: Default::default(),
                        size: vec2(paragraph_width, 0.0),
                    }),
                    ends_with_newline: !is_last_paragraph,
                });
            } else {
                line_break(&paragraph, job, &mut rows, elided);
                let placed_row = rows.last_mut().unwrap();
                placed_row.ends_with_newline = !is_last_paragraph;
            }
        }
    }

    rows
}

fn line_break(
    paragraph: &Paragraph,
    job: &LayoutJob,
    out_rows: &mut Vec<PlacedRow>,
    elided: &mut bool,
) {
    let wrap_width = job.effective_wrap_width();

    // Keeps track of good places to insert row break if we exceed `wrap_width`.
    let mut row_break_candidates = RowBreakCandidates::default();

    let mut first_row_indentation = paragraph.glyphs[0].pos.x;
    let mut row_start_x = 0.0;
    let mut row_start_idx = 0;

    // The first row of the paragraph is not indented, the rows it wraps onto are.
    let first_out_row = out_rows.len();
    let row_indent = |out_rows: &Vec<PlacedRow>| {
        if first_out_row < out_rows.len() {
            paragraph.wrap_indent
        } else {
            0.0
        }
    };

    for i in 0..paragraph.glyphs.len() {
        if job.wrap.max_rows <= out_rows.len() {
            *elided = true;
            break;
        }

        let potential_row_width = row_indent(out_rows) + paragraph.glyphs[i].max_x() - row_start_x;

        if wrap_width < potential_row_width {
            // Row break:

            if first_row_indentation > 0.0
                && !row_break_candidates.has_good_candidate(job.wrap.break_anywhere)
            {
                // Allow the first row to be completely empty, because we know there will be more space on the next row:
                // TODO(emilk): this records the height of this first row as zero, though that is probably fine since first_row_indentation usually comes with a first_row_min_height.
                out_rows.push(PlacedRow {
                    pos: pos2(0.0, f32::NAN),
                    row: Arc::new(Row {
                        section_index_at_start: paragraph.section_index_at_start,
                        glyphs: vec![],
                        visuals: Default::default(),
                        size: Vec2::ZERO,
                    }),
                    ends_with_newline: false,
                });
                row_start_x += first_row_indentation;
                first_row_indentation = 0.0;
            } else if let Some(last_kept_index) = row_break_candidates.get(job.wrap.break_anywhere)
            {
                let glyphs: Vec<Glyph> = paragraph.glyphs[row_start_idx..=last_kept_index]
                    .iter()
                    .copied()
                    .map(|mut glyph| {
                        glyph.pos.x -= row_start_x;
                        glyph
                    })
                    .collect();

                let section_index_at_start = glyphs[0].section_index;
                let paragraph_max_x = glyphs.last().unwrap().max_x();

                out_rows.push(PlacedRow {
                    pos: pos2(row_indent(out_rows), f32::NAN),
                    row: Arc::new(Row {
                        section_index_at_start,
                        glyphs,
                        visuals: Default::default(),
                        size: vec2(paragraph_max_x, 0.0),
                    }),
                    ends_with_newline: false,
                });

                // Start a new row:
                row_start_idx = last_kept_index + 1;
                row_start_x = paragraph.glyphs[row_start_idx].pos.x;
                row_break_candidates.forget_before_idx(row_start_idx);
                // `row_start_x` now includes the indentation, so later rows must not add it again:
                first_row_indentation = 0.0;
            } else {
                // Found no place to break, so we have to overrun wrap_width.
            }
        }

        row_break_candidates.add(i, &paragraph.glyphs[i..]);
    }

    if row_start_idx < paragraph.glyphs.len() {
        // Final row of text:

        if job.wrap.max_rows <= out_rows.len() {
            *elided = true; // can't fit another row
        } else {
            let paragraph_min_x = paragraph.glyphs[row_start_idx].pos.x - row_start_x;
            let paragraph_max_x = paragraph.glyphs.last().unwrap().max_x() - row_start_x;

            let glyphs: Vec<Glyph> = paragraph.glyphs[row_start_idx..]
                .iter()
                .copied()
                .map(|mut glyph| {
                    glyph.pos.x -= row_start_x + paragraph_min_x;
                    glyph
                })
                .collect();

            let section_index_at_start = glyphs[0].section_index;

            out_rows.push(PlacedRow {
                pos: pos2(row_indent(out_rows) + paragraph_min_x, 0.0),
                row: Arc::new(Row {
                    section_index_at_start,
                    glyphs,
                    visuals: Default::default(),
                    size: vec2(paragraph_max_x - paragraph_min_x, 0.0),
                }),
                ends_with_newline: false,
            });
        }
    }
}

/// Trims the last glyphs in the row and replaces it with an overflow character (e.g. `…`).
///
/// Called before we have any Y coordinates.
fn replace_last_glyph_with_overflow_character(
    fonts: &mut FontsImpl,
    pixels_per_point: f32,
    job: &LayoutJob,
    row: &mut Row,
) {
    let Some(overflow_character) = job.wrap.overflow_character else {
        return;
    };

    let mut section_index = row
        .glyphs
        .last()
        .map(|g| g.section_index)
        .unwrap_or(row.section_index_at_start);
    loop {
        let section = &job.sections[section_index as usize];
        let extra_letter_spacing = section.format.extra_letter_spacing;
        let family = fonts.family_key(&section.format.font_id.family);
        let font_size = section.format.font_id.size;

        let font_metrics =
            fonts.family_metrics(family, pixels_per_point, font_size, &section.format.coords);

        // A priority rasterizer may override the overflow character, just like any other glyph:
        let mut utf8 = [0_u8; 4];
        let raster = fonts.rasterize_cluster(
            FontPriority::Highest,
            family,
            overflow_character.encode_utf8(&mut utf8),
            pixels_per_point,
            font_size,
        );

        let (face_key, font_face_metrics, glyph_info) = if raster.is_some() {
            (
                FontFaceKey::INVALID,
                font_metrics.clone(),
                GlyphInfo::INVISIBLE,
            )
        } else {
            let face_key = fonts.resolve_face(family, overflow_character);
            let font_face_metrics = fonts
                .face(face_key)
                .map(|face| {
                    face.styled_metrics(pixels_per_point, font_size, &section.format.coords)
                })
                .unwrap_or_default();
            let (_, glyph_info) = fonts.glyph_info(family, overflow_character, &font_face_metrics);
            (face_key, font_face_metrics, glyph_info)
        };

        let overflow_glyph_x = if let Some(prev_glyph) = row.glyphs.last() {
            prev_glyph.max_x() + extra_letter_spacing
        } else {
            0.0 // TODO(emilk): heed paragraph leading_space 😬
        };
        let bidi_level = row.glyphs.last().map_or(0, |glyph| glyph.bidi_level);

        let advance_width_px = match &raster {
            Some(raster) => raster.advance_px,
            None => glyph_info.advance_width_unscaled.0 * font_face_metrics.px_scale_factor,
        };
        let replacement_glyph_width = advance_width_px / pixels_per_point;

        // Check if we're within width budget:
        if overflow_glyph_x + replacement_glyph_width <= job.effective_wrap_width()
            || row.glyphs.is_empty()
        {
            // we are done

            let OutlineGlyph {
                allocation: replacement_glyph_alloc,
                x_px,
            } = match &raster {
                Some(raster) => OutlineGlyph {
                    allocation: raster.allocation,
                    x_px: (overflow_glyph_x * pixels_per_point).round() as i32,
                },
                None => allocate_glyph_info(
                    fonts,
                    face_key,
                    &font_face_metrics,
                    glyph_info,
                    overflow_glyph_x * pixels_per_point,
                    overflow_character,
                ),
            };

            let line_height = section
                .format
                .line_height
                .unwrap_or(font_metrics.row_height);

            row.glyphs.push(Glyph {
                chr: overflow_character,
                pos: pos2(x_px as f32 / pixels_per_point, f32::NAN),
                advance_width: advance_width_px / pixels_per_point,
                line_height,
                font_face_height: font_face_metrics.row_height,
                font_face_ascent: font_face_metrics.ascent,
                font_height: font_metrics.row_height,
                font_ascent: font_metrics.ascent,
                uv_rect: replacement_glyph_alloc.uv_rect,
                is_color: replacement_glyph_alloc.is_color,
                bidi_level,
                section_index,
                first_vertex: 0, // filled in later
            });
            return;
        }

        // We didn't fit - pop the last glyph and try again.
        if let Some(last_glyph) = row.glyphs.pop() {
            section_index = last_glyph.section_index;
        } else {
            section_index = row.section_index_at_start;
        }
    }
}

/// Horizontally aligned the text on a row.
///
/// Ignores the Y coordinate.
fn halign_and_justify_row(
    point_scale: PointScale,
    placed_row: &mut PlacedRow,
    halign: Align,
    wrap_width: f32,
    justify: bool,
    keep_trailing_whitespace: bool,
) {
    #![expect(clippy::useless_let_if_seq)] // False positive

    let row = Arc::make_mut(&mut placed_row.row);

    if row.glyphs.is_empty() {
        return;
    }

    let num_leading_spaces = row
        .glyphs
        .iter()
        .take_while(|glyph| glyph.chr.is_whitespace())
        .count();

    let glyph_range = if num_leading_spaces == row.glyphs.len() {
        // There is only whitespace
        (0, row.glyphs.len())
    } else if keep_trailing_whitespace {
        (num_leading_spaces, row.glyphs.len())
    } else {
        let num_trailing_spaces = row
            .glyphs
            .iter()
            .rev()
            .take_while(|glyph| glyph.chr.is_whitespace())
            .count();

        (num_leading_spaces, row.glyphs.len() - num_trailing_spaces)
    };
    let num_glyphs_in_range = glyph_range.1 - glyph_range.0;
    assert!(num_glyphs_in_range > 0, "Should have at least one glyph");

    // Glyphs are indexed in logical order but placed in visual order
    // (see `reorder_row_visually`), so measure and shift them by x:
    let order = visual_order(row);
    let index_at = |pos: usize| order.as_ref().map_or(pos, |order| order[pos]);
    let kept = |i: usize| glyph_range.0 <= i && i < glyph_range.1;
    let first_kept = (0..row.glyphs.len())
        .find(|&pos| kept(index_at(pos)))
        .unwrap_or(0);
    let last_kept = (0..row.glyphs.len())
        .rev()
        .find(|&pos| kept(index_at(pos)))
        .unwrap_or(0);

    let original_min_x = row.glyphs[index_at(first_kept)].logical_rect().min.x;
    let original_max_x = row.glyphs[index_at(last_kept)].logical_rect().max.x;
    let original_width = original_max_x - original_min_x;

    let target_width = if justify && num_glyphs_in_range > 1 {
        wrap_width
    } else {
        original_width
    };

    let (target_min_x, target_max_x) = match halign {
        Align::LEFT => (0.0, target_width),
        Align::Center => (-target_width * 0.5, target_width * 0.5),
        Align::RIGHT => (-target_width, 0.0),
    };

    let num_spaces_in_range = row.glyphs[glyph_range.0..glyph_range.1]
        .iter()
        .filter(|glyph| glyph.chr.is_whitespace())
        .count();

    let mut extra_x_per_glyph = if num_glyphs_in_range == 1 {
        0.0
    } else {
        (target_width - original_width) / (num_glyphs_in_range as f32 - 1.0)
    };
    extra_x_per_glyph = extra_x_per_glyph.at_least(0.0); // Don't contract

    let mut extra_x_per_space = 0.0;
    if 0 < num_spaces_in_range && num_spaces_in_range < num_glyphs_in_range {
        // Add an integral number of pixels between each glyph,
        // and add the balance to the spaces:

        extra_x_per_glyph = point_scale.floor_to_pixel(extra_x_per_glyph);

        extra_x_per_space = (target_width
            - original_width
            - extra_x_per_glyph * (num_glyphs_in_range as f32 - 1.0))
            / (num_spaces_in_range as f32);
    }

    placed_row.pos.x = point_scale.round_to_pixel(target_min_x);
    let mut translate_x = -original_min_x - extra_x_per_glyph * first_kept as f32;

    for pos in 0..row.glyphs.len() {
        let glyph = &mut row.glyphs[index_at(pos)];
        glyph.pos.x += translate_x;
        glyph.pos.x = point_scale.round_to_pixel(glyph.pos.x);
        translate_x += extra_x_per_glyph;
        if glyph.chr.is_whitespace() {
            translate_x += extra_x_per_space;
        }
    }

    // Note we ignore the leading/trailing whitespace here!
    row.size.x = target_max_x - target_min_x;
}

/// Calculate the Y positions and tessellate the text.
fn galley_from_rows(
    point_scale: PointScale,
    job: Arc<LayoutJob>,
    mut rows: Vec<PlacedRow>,
    elided: bool,
    intrinsic_size: Vec2,
) -> Galley {
    let mut first_row_min_height = job.first_row_min_height;
    let mut cursor_y = 0.0;

    for placed_row in &mut rows {
        let mut max_row_height = first_row_min_height.at_least(placed_row.height());
        let row = Arc::make_mut(&mut placed_row.row);

        first_row_min_height = 0.0;
        for glyph in &row.glyphs {
            max_row_height = max_row_height.at_least(glyph.line_height);
        }
        max_row_height = point_scale.round_to_pixel(max_row_height);

        // Now position each glyph vertically:
        for glyph in &mut row.glyphs {
            let format = &job.sections[glyph.section_index as usize].format;

            // `font_ascent` is the ascent of the *primary* face, i.e. this row's
            // baseline. Every glyph goes on it, whichever fallback face it came from,
            // so that mixed scripts (latin and CJK, say) share one baseline.
            glyph.pos.y = glyph.font_ascent
                // Apply valign to the difference in height of the entire row,
                // and the line height of this glyph (which is the font height, unless explicitly set):
                + format.valign.to_factor() * (max_row_height - glyph.line_height)
                // If the line height was set explicitly (e.g. taller than the font),
                // we always center the text within that line height, like CSS does.
                // When `line_height` is not set, this is zero.
                + 0.5 * (glyph.line_height - glyph.font_height);

            glyph.pos.y = point_scale.round_to_pixel(glyph.pos.y);
        }

        placed_row.pos.y = cursor_y;
        row.size.y = max_row_height;

        cursor_y += max_row_height;
        cursor_y = point_scale.round_to_pixel(cursor_y); // TODO(emilk): it would be better to do the calculations in pixels instead.
    }

    let format_summary = format_summary(&job);

    let mut rect = Rect::ZERO;
    let mut mesh_bounds = Rect::NOTHING;
    let mut num_vertices = 0;
    let mut num_indices = 0;

    let mut scratch = BackgroundScratch::default();

    for placed_row in &mut rows {
        rect |= placed_row.rect();

        let row = Arc::make_mut(&mut placed_row.row);
        row.visuals = tessellate_row(point_scale, &job, &format_summary, &mut scratch, row);

        mesh_bounds |= row.visuals.mesh_bounds.translate(placed_row.pos.to_vec2());
        num_vertices += row.visuals.mesh.vertices.len();
        num_indices += row.visuals.mesh.indices.len();

        row.section_index_at_start = u32::MAX; // No longer in use.
        for glyph in &mut row.glyphs {
            glyph.section_index = u32::MAX; // No longer in use.
        }
    }

    let mut galley = Galley {
        job,
        rows,
        elided,
        rect,
        mesh_bounds,
        num_vertices,
        num_indices,
        pixels_per_point: point_scale.pixels_per_point,
        intrinsic_size,
    };

    if galley.job.round_output_to_gui {
        galley.round_output_to_gui();
    }

    galley
}

#[derive(Default)]
struct FormatSummary {
    any_background: bool,
    any_underline: bool,
    any_strikethrough: bool,
}

fn format_summary(job: &LayoutJob) -> FormatSummary {
    let mut format_summary = FormatSummary::default();
    for section in &job.sections {
        format_summary.any_background |= has_background(&section.format);
        format_summary.any_underline |= section.format.underline != Stroke::NONE;
        format_summary.any_strikethrough |= section.format.strikethrough != Stroke::NONE;
    }
    format_summary
}

/// Reused between rows, to avoid allocations when painting rounded backgrounds.
#[derive(Default)]
struct BackgroundScratch {
    points: Vec<Pos2>,
    path: Path,
}

fn tessellate_row(
    point_scale: PointScale,
    job: &LayoutJob,
    format_summary: &FormatSummary,
    scratch: &mut BackgroundScratch,
    row: &mut Row,
) -> RowVisuals {
    if row.glyphs.is_empty() {
        return Default::default();
    }

    let mut mesh = Mesh::default();

    mesh.reserve_triangles(row.glyphs.len() * 2);
    mesh.reserve_vertices(row.glyphs.len() * 4);

    if format_summary.any_background {
        add_row_backgrounds(point_scale, job, scratch, row, &mut mesh);
    }

    let glyph_index_start = mesh.indices.len();
    let glyph_vertex_start = mesh.vertices.len();
    tessellate_glyphs(point_scale, job, row, &mut mesh);
    let glyph_vertex_end = mesh.vertices.len();

    if format_summary.any_underline {
        add_row_hline(point_scale, row, &mut mesh, |glyph| {
            let format = &job.sections[glyph.section_index as usize].format;
            let stroke = format.underline;
            let y = glyph.font_rect().bottom();
            (stroke, y)
        });
    }

    if format_summary.any_strikethrough {
        add_row_hline(point_scale, row, &mut mesh, |glyph| {
            let format = &job.sections[glyph.section_index as usize].format;
            let stroke = format.strikethrough;
            let y = glyph.font_rect().center().y;
            (stroke, y)
        });
    }

    let mesh_bounds = mesh.calc_bounds();

    RowVisuals {
        mesh,
        mesh_bounds,
        glyph_index_start,
        glyph_vertex_range: glyph_vertex_start..glyph_vertex_end,
    }
}

/// Does this format paint anything behind its glyphs?
fn has_background(format: &TextFormat) -> bool {
    format.background != Color32::TRANSPARENT || !format.background_stroke.is_empty()
}

/// Create background for glyphs that have them.
/// Creates as few rectangular regions as possible.
fn add_row_backgrounds(
    point_scale: PointScale,
    job: &LayoutJob,
    scratch: &mut BackgroundScratch,
    row: &Row,
    mesh: &mut Mesh,
) {
    if row.glyphs.is_empty() {
        return;
    }

    let mut end_run = |start: Option<(&TextFormat, Rect)>, stop_x: f32| {
        if let Some((format, start_rect)) = start {
            let rect = Rect::from_min_max(start_rect.left_top(), pos2(stop_x, start_rect.bottom()));
            let rect = (rect + MarginF32::from(format.background_margin))
                .expand(format.expand_bg)
                .round_to_pixels(point_scale.pixels_per_point());
            let stroke = format.background_stroke;
            if format.background_corner_radius == CornerRadius::ZERO && stroke.is_empty() {
                // Common-case optimization
                mesh.add_colored_rect(rect, format.background);
            } else {
                let BackgroundScratch { points, path } = scratch;
                let feathering = 1.0 / point_scale.pixels_per_point();
                if format.background != Color32::TRANSPARENT {
                    crate::tessellator::path::rounded_rectangle(
                        points,
                        RoundedRect::new(rect, format.background_corner_radius),
                    );
                    path.clear();
                    path.add_line_loop(points);
                    path.fill(feathering, format.background, mesh);
                }
                if !stroke.is_empty() {
                    // Paint the stroke inside the background, so it never reaches outside it:
                    let half_width = 0.5 * stroke.width;
                    let corner_radius = format.background_corner_radius - half_width as u8;
                    crate::tessellator::path::rounded_rectangle(
                        points,
                        RoundedRect::new(rect.shrink(half_width), corner_radius),
                    );
                    path.clear();
                    path.add_line_loop(points);
                    path.stroke_closed(feathering, &stroke.into(), mesh);
                }
            }
        }
    };

    let mut run_start: Option<(&TextFormat, Rect)> = None;
    let mut last_rect = Rect::NAN;

    let order = visual_order(row);
    for pos in 0..row.glyphs.len() {
        let i = order.as_ref().map_or(pos, |order| order[pos]);
        let glyph = &row.glyphs[i];
        let format = &job.sections[glyph.section_index as usize].format;
        let rect = glyph.font_rect();

        if !has_background(format) {
            end_run(run_start.take(), last_rect.right());
        } else if let Some((start_format, start_rect)) = run_start {
            if start_format.background == format.background
                && start_format.background_stroke == format.background_stroke
                && start_rect.top() == rect.top()
                && start_rect.bottom() == rect.bottom()
                && start_format.expand_bg == format.expand_bg
                && start_format.background_margin == format.background_margin
                && start_format.background_corner_radius == format.background_corner_radius
            {
                // continue the same background rectangle
            } else {
                end_run(run_start.take(), last_rect.right());
                run_start = Some((format, rect));
            }
        } else {
            run_start = Some((format, rect));
        }

        last_rect = rect;
    }

    end_run(run_start.take(), last_rect.right());
}

fn tessellate_glyphs(point_scale: PointScale, job: &LayoutJob, row: &mut Row, mesh: &mut Mesh) {
    for glyph in &mut row.glyphs {
        glyph.first_vertex = mesh.vertices.len() as u32;
        let uv_rect = glyph.uv_rect;
        if !uv_rect.is_nothing() {
            let mut left_top = glyph.pos + uv_rect.offset;
            left_top.x = point_scale.round_to_pixel(left_top.x);
            left_top.y = point_scale.round_to_pixel(left_top.y);

            let rect = Rect::from_min_max(left_top, left_top + uv_rect.size);
            let uv = Rect::from_min_max(
                pos2(uv_rect.min[0] as f32, uv_rect.min[1] as f32),
                pos2(uv_rect.max[0] as f32, uv_rect.max[1] as f32),
            );

            let format = &job.sections[glyph.section_index as usize].format;

            // Color glyphs (e.g. color emoji) are untinted by the tessellator,
            // which is also where `Color32::PLACEHOLDER` and `override_text_color` are resolved.
            let color = format.color;

            if format.italics {
                let idx = mesh.vertices.len() as u32;
                mesh.add_triangle(idx, idx + 1, idx + 2);
                mesh.add_triangle(idx + 2, idx + 1, idx + 3);

                let top_offset = rect.height() * 0.25 * Vec2::X;

                mesh.vertices.push(Vertex {
                    pos: rect.left_top() + top_offset,
                    uv: uv.left_top(),
                    color,
                });
                mesh.vertices.push(Vertex {
                    pos: rect.right_top() + top_offset,
                    uv: uv.right_top(),
                    color,
                });
                mesh.vertices.push(Vertex {
                    pos: rect.left_bottom(),
                    uv: uv.left_bottom(),
                    color,
                });
                mesh.vertices.push(Vertex {
                    pos: rect.right_bottom(),
                    uv: uv.right_bottom(),
                    color,
                });
            } else {
                mesh.add_rect_with_uv(rect, uv, color);
            }
        }
    }
}

/// Add a horizontal line over a row of glyphs with a stroke and y decided by a callback.
fn add_row_hline(
    point_scale: PointScale,
    row: &Row,
    mesh: &mut Mesh,
    stroke_and_y: impl Fn(&Glyph) -> (Stroke, f32),
) {
    let mut path = crate::tessellator::Path::default(); // reusing path to avoid re-allocations.

    let mut end_line = |start: Option<(Stroke, Pos2)>, stop_x: f32| {
        if let Some((stroke, start)) = start {
            let stop = pos2(stop_x, start.y);
            path.clear();
            path.add_line_segment([start, stop]);
            let feathering = 1.0 / point_scale.pixels_per_point();
            path.stroke_open(feathering, &PathStroke::from(stroke), mesh);
        }
    };

    let mut line_start = None;
    let mut last_right_x = f32::NAN;

    let order = visual_order(row);
    for pos in 0..row.glyphs.len() {
        let i = order.as_ref().map_or(pos, |order| order[pos]);
        let glyph = &row.glyphs[i];
        let (stroke, mut y) = stroke_and_y(glyph);
        stroke.round_center_to_pixel(point_scale.pixels_per_point, &mut y);

        if stroke.is_empty() {
            end_line(line_start.take(), last_right_x);
        } else if let Some((existing_stroke, start)) = line_start {
            if existing_stroke == stroke && start.y == y {
                // continue the same line
            } else {
                end_line(line_start.take(), last_right_x);
                line_start = Some((stroke, pos2(glyph.pos.x, y)));
            }
        } else {
            line_start = Some((stroke, pos2(glyph.pos.x, y)));
        }

        last_right_x = glyph.max_x();
    }

    end_line(line_start.take(), last_right_x);
}

// ----------------------------------------------------------------------------

/// Keeps track of good places to break a long row of text.
/// Will focus primarily on spaces, secondarily on things like `-`
#[derive(Clone, Copy, Default)]
struct RowBreakCandidates {
    /// Breaking at ` ` or other whitespace
    /// is always the primary candidate.
    space: Option<usize>,

    /// Logograms (single character representing a whole word) or kana (Japanese hiragana and katakana) are good candidates for line break.
    cjk: Option<usize>,

    /// Breaking anywhere before a CJK character is acceptable too.
    pre_cjk: Option<usize>,

    /// Breaking at a dash is a super-
    /// good idea.
    dash: Option<usize>,

    /// This is nicer for things like URLs, e.g. www.
    /// example.com.
    punctuation: Option<usize>,

    /// Breaking after just random character is some
    /// times necessary.
    any: Option<usize>,
}

impl RowBreakCandidates {
    fn add(&mut self, index: usize, glyphs: &[Glyph]) {
        let chr = glyphs[0].chr;
        if is_breaking_space(chr) {
            self.space = Some(index);
        } else if is_cjk(chr) && (glyphs.len() == 1 || is_cjk_break_allowed(glyphs[1].chr)) {
            self.cjk = Some(index);
        } else if chr == '-' {
            self.dash = Some(index);
        } else if chr.is_ascii_punctuation() {
            self.punctuation = Some(index);
        } else if glyphs.len() > 1 && is_cjk(glyphs[1].chr) {
            self.pre_cjk = Some(index);
        }
        self.any = Some(index);
    }

    fn word_boundary(&self) -> Option<usize> {
        [self.space, self.cjk, self.pre_cjk]
            .into_iter()
            .max()
            .flatten()
    }

    fn has_good_candidate(&self, break_anywhere: bool) -> bool {
        if break_anywhere {
            self.any.is_some()
        } else {
            self.word_boundary().is_some()
        }
    }

    fn get(&self, break_anywhere: bool) -> Option<usize> {
        if break_anywhere {
            self.any
        } else {
            self.word_boundary()
                .or(self.dash)
                .or(self.punctuation)
                .or(self.any)
        }
    }

    fn forget_before_idx(&mut self, index: usize) {
        let Self {
            space,
            cjk,
            pre_cjk,
            dash,
            punctuation,
            any,
        } = self;
        if space.is_some_and(|s| s < index) {
            *space = None;
        }
        if cjk.is_some_and(|s| s < index) {
            *cjk = None;
        }
        if pre_cjk.is_some_and(|s| s < index) {
            *pre_cjk = None;
        }
        if dash.is_some_and(|s| s < index) {
            *dash = None;
        }
        if punctuation.is_some_and(|s| s < index) {
            *punctuation = None;
        }
        if any.is_some_and(|s| s < index) {
            *any = None;
        }
    }
}

// ----------------------------------------------------------------------------

/// Segment text into runs where each run uses a single font face.
///
/// Grapheme clusters are never split across runs: if a combining mark
/// falls back to a different font than its base character, it stays
/// with the base character's font (the shaper will handle it).
///
/// Clusters that a priority [`GlyphRasterizer`](crate::text::GlyphRasterizer)
/// handles get a run of their own, with [`TextRun::raster`] set.
///
/// A run also never crosses a change of bidi embedding level (`levels`, one
/// per byte of `text`, or `None` for text without right-to-left characters),
/// so each run is shaped in one direction.
///
/// NOTE: Segmentation is by font face and direction, not by Unicode script.
/// A run may mix scripts (e.g. Latin + Cyrillic) when they share the same
/// font, which is acceptable for scripts with similar shaping rules.
///
/// Results are appended to `out` (which is cleared first) to allow
/// the caller to reuse the allocation across calls.
fn segment_into_runs(
    fonts: &mut FontsImpl,
    ctx: &ShapingContext,
    text: &str,
    levels: Option<&[u8]>,
    out: &mut Vec<TextRun>,
) {
    use unicode_segmentation::UnicodeSegmentation as _;

    out.clear();

    for (byte_offset, grapheme_str) in text.grapheme_indices(true) {
        let bidi_level = levels.map_or(0, |levels| levels[byte_offset]);
        let byte_offset = ByteIndex(byte_offset);
        let byte_end = byte_offset + grapheme_str.len();

        if let Some(raster) = fonts.rasterize_cluster(
            FontPriority::Highest,
            ctx.family,
            grapheme_str,
            ctx.pixels_per_point,
            ctx.font_size,
        ) {
            out.push(TextRun {
                font_key: FontFaceKey::INVALID,
                byte_range: byte_offset..byte_end,
                bidi_level,
                raster: Some(raster),
            });
            continue;
        }

        let font_key = fonts.resolve_cluster_face(ctx.family, grapheme_str);

        if fonts.face(font_key).is_none() {
            // The family has no font at all, so there is nothing to shape with.
            // Still emit a glyph per cluster, or cursors and selections break.
            let raster = fonts.fontless_cluster(
                ctx.family,
                grapheme_str,
                ctx.pixels_per_point,
                ctx.font_size,
            );
            out.push(TextRun {
                font_key,
                byte_range: byte_offset..byte_end,
                bidi_level,
                raster: Some(raster),
            });
            continue;
        }

        if let Some(last_run) = out.last_mut()
            && last_run.raster.is_none()
            && last_run.font_key == font_key
            && last_run.bidi_level == bidi_level
        {
            last_run.byte_range.end = byte_end;
            continue;
        }
        out.push(TextRun {
            font_key,
            byte_range: byte_offset..byte_end,
            bidi_level,
            raster: None,
        });
    }
}

/// The resolved bidi embedding level (UAX #9) of every byte of `text`,
/// or `None` when the text has no right-to-left character, which keeps
/// the common case free of any bidi work.
///
/// Paragraph direction is taken from the first strong character (rules P2/P3),
/// the same as `dir="auto"` in a browser.
fn bidi_levels(text: &str, direction: TextDirection) -> Option<Vec<u8>> {
    if text.is_ascii() && direction != TextDirection::RightToLeft {
        return None;
    }
    let default_paragraph_level = match direction {
        TextDirection::Auto => None,
        TextDirection::LeftToRight => Some(unicode_bidi::Level::ltr()),
        TextDirection::RightToLeft => Some(unicode_bidi::Level::rtl()),
    };
    let info = unicode_bidi::BidiInfo::new(text, default_paragraph_level);
    (direction == TextDirection::RightToLeft || info.has_rtl())
        .then(|| info.levels.iter().map(|level| level.number()).collect())
}

/// The clusters of a shaped buffer, as ranges of glyph indices, in _logical_ order.
///
/// The shaper returns glyphs in visual order, which for a right-to-left run
/// is cluster-by-cluster reversed. Walking the clusters backwards restores
/// logical order while keeping the glyphs inside a cluster (a base and its
/// marks) in shaper order, because the marks' offsets are relative to the base.
fn logical_clusters(infos: &[harfrust::GlyphInfo], rtl: bool) -> LogicalClusters<'_> {
    LogicalClusters {
        infos,
        remaining: 0..infos.len(),
        rtl,
    }
}

/// See [`logical_clusters`].
struct LogicalClusters<'a> {
    infos: &'a [harfrust::GlyphInfo],

    /// The glyphs not yet yielded, consumed from the front (left-to-right)
    /// or from the back (right-to-left).
    remaining: Range<usize>,

    rtl: bool,
}

impl Iterator for LogicalClusters<'_> {
    type Item = Range<usize>;

    fn next(&mut self) -> Option<Range<usize>> {
        let infos = self.infos;
        let unyielded = &infos[self.remaining.clone()];
        let (first, last) = (unyielded.first()?, unyielded.last()?);
        let offset = self.remaining.start;

        if self.rtl {
            let start = unyielded
                .iter()
                .rposition(|info| info.cluster != last.cluster)
                .map_or(0, |i| i + 1);
            self.remaining.end = offset + start;
            Some(offset + start..offset + unyielded.len())
        } else {
            let end = unyielded
                .iter()
                .position(|info| info.cluster != first.cluster)
                .unwrap_or(unyielded.len());
            self.remaining.start = offset + end;
            Some(offset..offset + end)
        }
    }
}

/// The glyph indices of `row` sorted by where the glyphs are placed.
///
/// `None` for rows without right-to-left glyphs, which are already in visual order
/// (this keeps the common case allocation-free).
fn visual_order(row: &Row) -> Option<Vec<usize>> {
    if !row.glyphs.iter().any(Glyph::is_rtl) {
        return None;
    }
    let mut order: Vec<usize> = (0..row.glyphs.len()).collect();
    order.sort_by(|&a, &b| row.glyphs[a].pos.x.total_cmp(&row.glyphs[b].pos.x));
    Some(order)
}

/// Place the glyphs of a row in visual order (UAX #9 rule L2) by rewriting their x.
///
/// On entry `row.glyphs` is in logical order with increasing x, as
/// [`layout_shaped_run`] left it. It stays in logical order, so a glyph's
/// index is still its char index; only the positions move.
///
/// A block is one advancing glyph and the zero-width glyphs after it
/// (combining marks, the continuation glyphs of a cluster). Blocks move as
/// units so a mark stays over its base.
fn reorder_row_visually(point_scale: PointScale, row: &mut Row) {
    let glyphs = &mut row.glyphs;
    if glyphs.len() < 2 {
        return;
    }

    let mut blocks: Vec<Range<usize>> = Vec::new();
    for (i, glyph) in glyphs.iter().enumerate() {
        match blocks.last_mut() {
            Some(last) if glyph.advance_width <= 0.0 => last.end = i + 1,
            _ => blocks.push(i..i + 1),
        }
    }
    let levels: Vec<u8> = blocks
        .iter()
        .map(|block| glyphs[block.start].bidi_level)
        .collect();
    let origins: Vec<f32> = blocks
        .iter()
        .map(|block| glyphs[block.start].pos.x)
        .collect();
    // A block's width is the distance to the next one, which includes any
    // extra letter spacing; the last block ends where its glyphs end.
    let widths: Vec<f32> = blocks
        .iter()
        .enumerate()
        .map(|(b, block)| match origins.get(b + 1) {
            Some(next_origin) => next_origin - origins[b],
            None => {
                glyphs[block.clone()]
                    .iter()
                    .map(Glyph::max_x)
                    .fold(origins[b], f32::max)
                    - origins[b]
            }
        })
        .collect();

    // L2: from the highest level down to the lowest odd level,
    // reverse every maximal sequence of blocks at that level or higher.
    let Some(lowest_odd) = levels.iter().copied().filter(|l| l % 2 == 1).min() else {
        return;
    };
    let highest = levels.iter().copied().max().unwrap_or(0);
    let mut order: Vec<usize> = (0..blocks.len()).collect();
    for level in (lowest_odd..=highest).rev() {
        let mut i = 0;
        while i < order.len() {
            if levels[order[i]] < level {
                i += 1;
                continue;
            }
            let start = i;
            while i < order.len() && level <= levels[order[i]] {
                i += 1;
            }
            order[start..i].reverse();
        }
    }

    let mut pen = origins[0];
    for &b in &order {
        for glyph in &mut glyphs[blocks[b].clone()] {
            glyph.pos.x = point_scale.round_to_pixel(pen + (glyph.pos.x - origins[b]));
        }
        pen += widths[b];
    }
}

/// Shape a text run into `buffer`, replacing its (empty) contents with positioned glyphs.
///
/// The caller should iterate `glyph_infos()` / `glyph_positions()` (both
/// `Copy` slices) and convert font units to pixels using `metrics.px_scale_factor`.
/// After iteration, recycle the buffer via `buffer.clear()`.
fn shape_text(
    font_face: &FontFace,
    text: &str,
    rtl: bool,
    coords: &VariationCoords,
    buffer: &mut harfrust::Buffer,
    flags: harfrust::BufferFlags,
) {
    let base_font = font_face.shaper_font();
    let tweak = font_face.tweak();

    // Use a variable font instance if variation coordinates are set.
    let variations = iter::chain(tweak.coords.as_ref(), coords.as_ref());
    let instance = variations
        .clone()
        .next()
        .is_some()
        .then(|| base_font.instance_builder().variations(variations).build());
    let font = instance.as_ref().unwrap_or(base_font);

    buffer.set_flags(flags);
    buffer.push_str(text);
    // The direction is decided by the bidi algorithm, per run;
    // the shaper only guesses the script (and would guess the direction wrong
    // for digits inside right-to-left text).
    buffer.set_direction(if rtl {
        harfrust::Direction::RightToLeft
    } else {
        harfrust::Direction::LeftToRight
    });
    buffer.guess_segment_properties();

    let shaper_font = harfrust::ShaperFont::new(font);
    if let Err(err) = harfrust::shape(&shaper_font, buffer, harfrust::ShapeOptions::new()) {
        debug_assert!(false, "harfrust failed to shape {text:?}: {err}");
        buffer.clear();
    }
}

// ----------------------------------------------------------------------------

#[cfg(test)]
mod tests {

    use super::{super::*, *};
    use crate::{ColorImage, text::cursor::CCursor};

    fn test_fonts() -> FontsImpl {
        FontsImpl::new(TextOptions::default(), FontDefinitions::default())
    }

    fn layout_without_fonts(text: &str, policy: MissingGlyphPolicy) -> Arc<Galley> {
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::empty())
            .with_missing_glyph_policy(policy);
        fonts.with_pixels_per_point(2.0).layout_no_wrap(
            text.to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
        )
    }

    /// The number of vertices painted behind the glyphs of a one-row `format` galley.
    fn background_vertex_count(format: TextFormat) -> usize {
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::default());
        let job = LayoutJob::single_section("code".to_owned(), format);
        let galley = fonts.with_pixels_per_point(1.0).layout_job(job);
        galley.rows[0].visuals.glyph_vertex_range.start
    }

    #[test]
    fn decorations_stay_in_a_row_with_a_tall_line_height() {
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::default());
        let mut fonts = fonts.with_pixels_per_point(1.0);
        let plain = TextFormat {
            line_height: Some(40.0),
            ..TextFormat::simple(FontId::monospace(14.0), Color32::WHITE)
        };
        let stroke = Stroke::new(1.0, Color32::RED);

        let format = TextFormat {
            background: Color32::GRAY,
            underline: stroke,
            ..plain.clone()
        };
        let galley = fonts.layout_job(LayoutJob::single_section("code".to_owned(), format));
        let (row, painted) = (galley.rect.y_range(), galley.mesh_bounds.y_range());
        assert!(
            row.contains(painted.min) && row.contains(painted.max),
            "the background and the underline {painted:?} are outside the row {row:?}"
        );

        let format = TextFormat {
            strikethrough: stroke,
            ..plain
        };
        let galley = fonts.layout_job(LayoutJob::single_section("code".to_owned(), format));
        let row = &galley.rows[0];
        let mut strikethrough = Rect::NOTHING;
        for vertex in &row.visuals.mesh.vertices[row.visuals.glyph_vertex_range.end..] {
            strikethrough.extend_with(vertex.pos);
        }
        let strikethrough_y = strikethrough.center().y;
        assert!(
            row.glyphs[0]
                .font_rect()
                .y_range()
                .expand(0.5)
                .contains(strikethrough_y),
            "the strikethrough at {strikethrough_y} is outside the font {:?}",
            row.glyphs[0].font_rect()
        );
    }

    /// Regression test for <https://github.com/emilk/egui/issues/8968>:
    /// an indented first row that breaks normally must not shift a later unbreakable row left.
    #[test]
    fn indented_text_with_an_unbreakable_word_stays_inside_the_row() {
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::default());
        let mut fonts = fonts.with_pixels_per_point(1.0);
        let mut job = LayoutJob::single_section(
            format!("Foo: {}", "o".repeat(60)),
            TextFormat::simple(FontId::monospace(14.0), Color32::WHITE),
        );
        job.sections[0].leading_space = 40.0;
        job.wrap.max_width = 100.0;
        let galley = fonts.layout_job(job);

        assert!(
            1 < galley.rows.len(),
            "the long word should wrap onto its own row"
        );
        for row in &galley.rows {
            let row_left = row.pos.x + row.glyphs.first().map_or(0.0, |glyph| glyph.pos.x);
            assert!(
                0.0 <= row_left,
                "row starts at {row_left}, left of the galley"
            );
        }
        assert!(0.0 <= galley.rect.min.x, "{:?}", galley.rect);
    }

    #[test]
    fn background_stroke_is_painted_with_or_without_a_fill() {
        let plain = TextFormat::simple(FontId::monospace(14.0), Color32::WHITE);
        let stroke = Stroke::new(1.0, Color32::RED);

        assert_eq!(background_vertex_count(plain.clone()), 0);

        let outline_only = TextFormat {
            background_stroke: stroke,
            ..plain.clone()
        };
        assert!(0 < background_vertex_count(outline_only));

        let filled = TextFormat {
            background: Color32::GRAY,
            background_corner_radius: CornerRadius::same(2),
            ..plain.clone()
        };
        let filled_and_outlined = TextFormat {
            background_stroke: stroke,
            ..filled.clone()
        };
        assert!(background_vertex_count(filled) < background_vertex_count(filled_and_outlined));
    }

    /// Lay out `paragraphs`, each `(text, wrap_indent)` its own section, wrapped at `wrap_width`.
    fn layout_with_wrap_indents(paragraphs: &[(&str, f32)], wrap_width: f32) -> Arc<Galley> {
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::default());
        let mut job = LayoutJob::default();
        for &(text, wrap_indent) in paragraphs {
            let start = job.text.len();
            job.text += text;
            job.sections.push(LayoutSection {
                wrap_indent,
                ..LayoutSection::new(
                    ByteIndex(start)..ByteIndex(job.text.len()),
                    TextFormat::simple(FontId::proportional(14.0), Color32::WHITE),
                )
            });
        }
        job.wrap.max_width = wrap_width;
        fonts.with_pixels_per_point(1.0).layout_job(job)
    }

    #[test]
    fn wrap_indent_moves_only_the_wrapped_rows() {
        let wrap_width = 100.0;
        let galley =
            layout_with_wrap_indents(&[("- one two three four five six seven", 12.0)], wrap_width);

        assert!(3 <= galley.rows.len(), "{} rows", galley.rows.len());
        assert_eq!(galley.rows[0].pos.x, 0.0);
        for row in &galley.rows[1..] {
            assert_eq!(row.pos.x, 12.0);
            assert!(row.rect().max.x <= wrap_width, "{:?} overflows", row.rect());
        }
    }

    #[test]
    fn wrap_indent_comes_from_the_section_that_starts_the_paragraph() {
        let galley = layout_with_wrap_indents(
            &[
                ("- one two three four five six seven\n", 12.0),
                ("- one two three four five six seven", 24.0),
            ],
            100.0,
        );

        let second_paragraph = galley
            .rows
            .iter()
            .position(|row| row.ends_with_newline)
            .unwrap()
            + 1;
        assert_eq!(galley.rows[second_paragraph].pos.x, 0.0);
        assert_eq!(galley.rows[second_paragraph + 1].pos.x, 24.0);
    }

    #[test]
    fn wrap_indent_does_nothing_to_a_row_that_fits() {
        let galley = layout_with_wrap_indents(&[("- one", 12.0)], 100.0);

        assert_eq!(galley.rows.len(), 1);
        assert_eq!(galley.rows[0].pos.x, 0.0);
    }

    /// Chinese closes a clause with full-width marks (，：；？！）), and those must never start a row:
    /// <https://en.wikipedia.org/wiki/Line_breaking_rules_in_East_Asian_languages>
    #[test]
    fn cjk_row_never_starts_with_full_width_closing_punctuation() {
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::empty())
            .with_missing_glyph_policy(MissingGlyphPolicy::Tofu);
        let mut fonts = fonts.with_pixels_per_point(2.0);
        let font_id = FontId::proportional(14.0);
        let text = "一二三，四五六：七八九？十一二！三四五）六七八";
        let one = fonts
            .layout_no_wrap("一".to_owned(), font_id.clone(), Color32::WHITE)
            .size()
            .x;
        // Every width that fits a few glyphs, so some row would end just before each mark.
        for glyphs in 2..12 {
            let width = one * glyphs as f32 + 0.5 * one;
            let galley = fonts.layout(text.to_owned(), font_id.clone(), Color32::WHITE, width);
            for placed in galley.rows.iter().skip(1) {
                let first = placed.row.glyphs.first().map(|g| g.chr);
                assert!(
                    !matches!(first, Some('，' | '：' | '？' | '！' | '）')),
                    "a row starts with {first:?} at {glyphs} glyphs wide"
                );
            }
        }
    }

    /// Glyphs from a fallback face must sit on the baseline of the primary face.
    ///
    /// The y position used to come from the ascent of whichever face the glyph was found
    /// in, plus a term centering that face's box in the row. So as soon as a row mixed
    /// scripts, its glyphs landed on different baselines, and a face much taller than the
    /// primary one (a CJK fallback, say) was pushed above the row, clipping its glyphs.
    #[test]
    #[cfg(feature = "monochrome_emoji_fonts")] // Needs a fallback face with non-latin metrics
    fn glyphs_from_different_faces_share_one_baseline() {
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::default());
        let font_id = FontId::proportional(40.0);
        let mut view = fonts.with_pixels_per_point(1.0);

        // The primary face alone decides the baseline, so latin-only text tells us the
        // y position that every other glyph in the same section has to share:
        let latin = view.layout_no_wrap("Ag".to_owned(), font_id.clone(), Color32::WHITE);
        let expected_y = latin.rows[0].row.glyphs[0].pos.y;

        let galley = view.layout_no_wrap("Ag👋".to_owned(), font_id, Color32::WHITE);
        let glyphs = &galley.rows[0].row.glyphs;
        // Without this the test would pass trivially if no fallback face was involved:
        assert!(
            glyphs.iter().any(|g| g.font_face_ascent != g.font_ascent),
            "no glyph came from a fallback face with different metrics"
        );
        for glyph in glyphs {
            assert_eq!(
                glyph.pos.y, expected_y,
                "{:?} is not on the baseline of the primary face",
                glyph.chr
            );
        }
    }

    /// With no font at all we still need one glyph per character and rows with height,
    /// or text cursors get clamped to 0 and text edits lose their contents.
    #[test]
    fn no_font_still_gives_one_glyph_per_char() {
        let galley = layout_without_fonts("ab c", MissingGlyphPolicy::Tofu);

        assert_eq!(galley.rows.len(), 1);
        let row = &galley.rows[0].row;
        assert_eq!(row.glyphs.len(), 4);
        assert!(0.0 < row.height(), "row should have height: {row:?}");
        assert!(0.0 < row.size.x, "row should have width: {row:?}");

        // Every character gets a tofu box, whitespace included:
        for (i, glyph) in row.glyphs.iter().enumerate() {
            assert!(!glyph.uv_rect.is_nothing(), "glyph {i}: {glyph:?}");
            assert!(0.0 < glyph.advance_width, "glyph {i}: {glyph:?}");
            assert_eq!(galley.clamp_cursor(&CCursor::new(i)).index.0, i);
            assert!(
                glyph.pos.x.is_finite() && glyph.pos.y.is_finite(),
                "{glyph:?}"
            );
        }
        assert_eq!(galley.clamp_cursor(&CCursor::new(4)).index.0, 4);
        assert_eq!(galley.end().index.0, 4);
    }

    #[test]
    fn no_font_tofu_is_cached_across_layouts() {
        let mut fonts = Fonts::new(TextOptions::default(), FontDefinitions::empty());
        let mut view = fonts.with_pixels_per_point(1.0);
        let a = view.layout_no_wrap("a".into(), FontId::proportional(14.0), Color32::WHITE);
        let b = view.layout_no_wrap("b".into(), FontId::proportional(14.0), Color32::WHITE);
        assert_eq!(
            a.rows[0].row.glyphs[0].uv_rect.min, b.rows[0].row.glyphs[0].uv_rect.min,
            "the same synthetic tofu box should be reused"
        );
    }

    #[test]
    #[should_panic(expected = "No glyph for \"a\" (U+0061) in Proportional")]
    fn missing_glyph_policy_panic_without_fonts() {
        let _ = layout_without_fonts("a", MissingGlyphPolicy::Panic);
    }

    #[test]
    #[should_panic(expected = "No glyph for \" \" (U+0020) in Proportional")]
    fn missing_glyph_policy_panic_without_fonts_includes_whitespace() {
        let _ = layout_without_fonts(" ", MissingGlyphPolicy::Panic);
    }

    #[test]
    fn no_font_newline_still_breaks_rows() {
        let galley = layout_without_fonts(" \t\n ", MissingGlyphPolicy::Tofu);
        assert_eq!(galley.rows.len(), 2);
        assert_eq!(galley.rows[0].row.glyphs.len(), 2);
        assert_eq!(galley.rows[1].row.glyphs.len(), 1);
    }

    #[test]
    #[cfg(feature = "default_fonts")] // Needs `hack_only`
    #[should_panic(
        expected = "No glyph for \"😀\" (U+1F600) in Proportional. Installed fonts: [\"Hack\"]"
    )]
    fn missing_glyph_policy_panic_with_fonts() {
        let mut fonts = Fonts::new(TextOptions::default(), hack_only())
            .with_missing_glyph_policy(MissingGlyphPolicy::Panic);
        let _ = fonts.with_pixels_per_point(1.0).layout_no_wrap(
            "a😀".into(),
            FontId::proportional(14.0),
            Color32::WHITE,
        );
    }

    /// Fonts have no glyphs for control characters like `\t`; that is not a missing glyph.
    #[test]
    #[cfg(feature = "default_fonts")] // Needs `hack_only`
    fn missing_glyph_policy_panic_ignores_tab_with_fonts() {
        let mut fonts = Fonts::new(TextOptions::default(), hack_only())
            .with_missing_glyph_policy(MissingGlyphPolicy::Panic);
        let galley = fonts.with_pixels_per_point(1.0).layout_no_wrap(
            "a\tb".into(),
            FontId::proportional(14.0),
            Color32::WHITE,
        );
        assert_eq!(galley.rows[0].row.glyphs.len(), 3);
    }

    #[test]
    #[cfg(feature = "default_fonts")] // Needs `hack_only`
    fn missing_glyph_policy_panic_is_satisfied_by_a_fallback_rasterizer() {
        let rasterizer = GlyphRasterizer::new("test", |_: &GlyphRasterizerRequest<'_>| {
            Some(white_raster_glyph())
        });
        let mut fonts = Fonts::new(TextOptions::default(), hack_only())
            .with_glyph_rasterizer(rasterizer)
            .with_missing_glyph_policy(MissingGlyphPolicy::Panic);
        let galley = fonts.with_pixels_per_point(1.0).layout_no_wrap(
            "a😀".into(),
            FontId::proportional(14.0),
            Color32::WHITE,
        );
        assert_eq!(galley.rows[0].row.glyphs.len(), 2);
    }

    /// Only `Hack`, which has no emoji.
    #[cfg(feature = "default_fonts")]
    fn hack_only() -> FontDefinitions {
        let mut definitions = FontDefinitions::empty();
        definitions.font_data.insert(
            "Hack".to_owned(),
            Arc::new(FontData::from_static(epaint_default_fonts::HACK_REGULAR)),
        );
        definitions
            .families
            .insert(FontFamily::Proportional, vec!["Hack".to_owned()]);
        definitions
    }

    /// Hack composes `ǻ` from `å` plus an acute: two glyphs for one character.
    #[test]
    #[cfg(feature = "default_fonts")]
    fn a_letter_the_font_composes_from_several_glyphs_is_one_glyph() {
        let mut fonts = FontsImpl::new(TextOptions::default(), hack_only());
        let composed = layout_simple(&mut fonts, "aǻb");
        let plain = layout_simple(&mut fonts, "aåb");

        let glyphs = &composed.rows[0].row.glyphs;
        let chars: Vec<char> = glyphs.iter().map(|glyph| glyph.chr).collect();
        assert_eq!(chars, ['a', 'ǻ', 'b']);

        let letter = &glyphs[1];
        assert!(!letter.uv_rect.is_nothing(), "the composed letter is drawn");
        assert!(
            plain.rows[0].row.glyphs[1].uv_rect.size.y < letter.uv_rect.size.y,
            "its bitmap covers the acute above the ring"
        );
        assert_eq!(
            composed.size(),
            plain.size(),
            "the cluster keeps the shaper's advance"
        );

        for i in 0..=3 {
            let cursor = CCursor {
                index: CharIndex(i),
                prefer_next_row: false,
            };
            let rect = composed.pos_from_cursor(cursor);
            let back = composed.cursor_from_pos(rect.center().to_vec2());
            assert_eq!(back.index.0, i, "cursor round-trip at {i}");
        }
    }

    #[test]
    fn color_raster_glyph_is_not_tinted() {
        let rasterizer = GlyphRasterizer::new("test", |request: &GlyphRasterizerRequest<'_>| {
            (request.cluster == "한").then(color_raster_glyph)
        });
        let mut fonts = FontsImpl::new(TextOptions::default(), FontDefinitions::default())
            .with_glyph_rasterizer(rasterizer);

        // Returns the tessellated vertex color of 'a' (a normal glyph) and '한' (a color glyph).
        let mut glyph_colors = |text_color: Color32, override_text_color: Option<Color32>| {
            let job = LayoutJob::simple(
                "a한".into(),
                FontId::proportional(14.0),
                text_color,
                f32::INFINITY,
            );
            let galley = layout(&mut fonts, 1.0, Arc::new(job));
            let row = &galley.rows[0].row;
            assert!(!row.glyphs[0].is_color);
            assert!(row.glyphs[1].is_color);
            let first_vertices = [
                row.glyphs[0].first_vertex as usize,
                row.glyphs[1].first_vertex as usize,
            ];

            let mut text_shape =
                crate::TextShape::new(Pos2::ZERO, Arc::new(galley), Color32::GREEN);
            text_shape.override_text_color = override_text_color;
            let mut mesh = crate::Mesh::default();
            crate::Tessellator::new(1.0, Default::default(), [1024, 1024], vec![])
                .tessellate_text(&text_shape, &mut mesh);
            first_vertices.map(|i| mesh.vertices[i].color)
        };

        let half_alpha = Color32::from_white_alpha(128);

        // Explicit text color:
        assert_eq!(
            glyph_colors(Color32::BLUE, None),
            [Color32::BLUE, Color32::WHITE]
        );

        // Delayed text color, resolved by the tessellator (used by most widgets):
        assert_eq!(
            glyph_colors(Color32::PLACEHOLDER, None),
            [Color32::GREEN, Color32::WHITE]
        );

        // Override, e.g. for disabled widgets. The alpha should still apply:
        assert_eq!(
            glyph_colors(Color32::BLUE, Some(Color32::from_black_alpha(128))),
            [Color32::from_black_alpha(128), half_alpha]
        );
    }

    #[test]
    fn color_raster_glyph_keeps_color_in_atlas() {
        let rasterizer = GlyphRasterizer::new("test", |_: &GlyphRasterizerRequest<'_>| {
            Some(color_raster_glyph())
        });
        // The default transfer function discards color for regular (white) glyphs:
        let options = TextOptions {
            color_transfer_function: crate::FontColorTransferFunction::TwoCoverageMinusCoverageSq,
            ..Default::default()
        };
        let mut fonts =
            Fonts::new(options, FontDefinitions::default()).with_glyph_rasterizer(rasterizer);
        let galley = fonts.with_pixels_per_point(1.0).layout_no_wrap(
            "한".into(),
            FontId::proportional(14.0),
            Color32::WHITE,
        );

        let [x, y] = galley.rows[0].row.glyphs[0].uv_rect.min;
        assert_eq!(fonts.image()[(x as usize, y as usize)], Color32::RED);
    }

    /// A rasterizer that records the requests it gets and returns a fixed glyph.
    fn recording_rasterizer(
        requests: &Arc<crate::mutex::Mutex<Vec<(String, FontFamily)>>>,
        result: Option<RasterizedGlyph>,
    ) -> GlyphRasterizer {
        let requests = Arc::clone(requests);
        GlyphRasterizer::new(
            unique_test_key(),
            move |request: &GlyphRasterizerRequest<'_>| {
                requests
                    .lock()
                    .push((request.cluster.to_owned(), request.family.clone()));
                result.clone()
            },
        )
    }

    fn white_raster_glyph() -> RasterizedGlyph {
        RasterizedGlyph {
            bitmap: GlyphBitmap {
                image: ColorImage::new([1, 1], vec![Color32::WHITE]),
                offset_px: Vec2::ZERO,
                is_color: false,
            },
            advance_px: 10.0,
        }
    }

    /// Each test rasterizer needs its own [`GlyphRasterizer::key`], or they would replace each other.
    fn unique_test_key() -> String {
        static COUNTER: core::sync::atomic::AtomicUsize = core::sync::atomic::AtomicUsize::new(0);
        let n = COUNTER.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
        format!("test rasterizer {n}")
    }

    fn color_raster_glyph() -> RasterizedGlyph {
        RasterizedGlyph {
            bitmap: GlyphBitmap {
                image: ColorImage::new([1, 1], vec![Color32::RED]),
                is_color: true,
                ..white_raster_glyph().bitmap
            },
            ..white_raster_glyph()
        }
    }

    /// `(chr, is_color, has_pixels)` for each glyph.
    #[cfg(feature = "default_fonts")]
    fn glyph_summary(galley: &Galley) -> Vec<(char, bool, bool)> {
        galley
            .rows
            .iter()
            .flat_map(|row| &row.row.glyphs)
            .map(|glyph| (glyph.chr, glyph.is_color, !glyph.uv_rect.is_nothing()))
            .collect()
    }

    #[test]
    #[cfg(feature = "default_fonts")] // Needs `hack_only`
    fn rasterized_sequence_keeps_one_glyph_per_char() {
        let requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let rasterizer = recording_rasterizer(&requests, Some(color_raster_glyph()));
        // No font has the emoji, so the rasterizer gets the whole cluster:
        let mut fonts =
            FontsImpl::new(TextOptions::default(), hack_only()).with_glyph_rasterizer(rasterizer);
        let family = "👨\u{200D}👩\u{200D}👧";
        let job = LayoutJob::simple(
            family.to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley = layout(&mut fonts, 1.0, Arc::new(job));

        // One visible glyph for the whole cluster, plus zero-width continuation glyphs:
        let summary = glyph_summary(&galley);
        assert_eq!(summary.len(), family.chars().count());
        assert_eq!(summary[0], ('👨', true, true));
        assert!(summary[1..].iter().all(|(_, _, has_pixels)| !has_pixels));
        assert_eq!(
            *requests.lock(),
            [(family.to_owned(), FontFamily::Proportional)]
        );
    }

    #[test]
    fn raster_glyph_cache_is_keyed_by_family() {
        let requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let rasterizer = recording_rasterizer(&requests, Some(white_raster_glyph()));
        let mut fonts = FontsImpl::new(TextOptions::default(), FontDefinitions::default())
            .with_glyph_rasterizer(rasterizer);

        for family in [FontFamily::Proportional, FontFamily::Monospace] {
            let job = LayoutJob::simple(
                "한".into(),
                FontId::new(14.0, family),
                Color32::WHITE,
                f32::INFINITY,
            );
            layout(&mut fonts, 1.0, Arc::new(job));
        }

        assert_eq!(
            *requests.lock(),
            vec![
                ("한".to_owned(), FontFamily::Proportional),
                ("한".to_owned(), FontFamily::Monospace),
            ]
        );
    }

    #[test]
    fn raster_glyph_failure_is_cached_and_falls_back_to_replacement() {
        let requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let rasterizer = recording_rasterizer(&requests, None);
        let mut fonts = FontsImpl::new(TextOptions::default(), FontDefinitions::default())
            .with_glyph_rasterizer(rasterizer);
        let job = Arc::new(LayoutJob::simple(
            "한".into(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        ));

        let galley = layout(&mut fonts, 1.0, Arc::clone(&job));
        layout(&mut fonts, 1.0, job);

        assert_eq!(requests.lock().len(), 1, "Failures should be cached");
        let glyph = &galley.rows[0].row.glyphs[0];
        assert_eq!(glyph.chr, '한');
        assert!(
            !glyph.uv_rect.is_nothing(),
            "Should render the `.notdef` glyph"
        );
    }

    /// A priority rasterizer that only handles `cluster`, and records every request.
    fn priority_rasterizer_for(
        cluster: &'static str,
        requests: &Arc<crate::mutex::Mutex<Vec<(String, FontFamily)>>>,
    ) -> GlyphRasterizer {
        let requests = Arc::clone(requests);
        GlyphRasterizer::new(
            unique_test_key(),
            move |request: &GlyphRasterizerRequest<'_>| {
                requests
                    .lock()
                    .push((request.cluster.to_owned(), request.family.clone()));
                (request.cluster == cluster).then(color_raster_glyph)
            },
        )
        .with_priority(FontPriority::Highest)
    }

    fn layout_simple(fonts: &mut FontsImpl, text: &str) -> Galley {
        let job = LayoutJob::simple(
            text.to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        layout(fonts, 1.0, Arc::new(job))
    }

    #[test]
    #[cfg(feature = "default_fonts")] // The font must have `…` for the override to mean anything
    fn priority_rasterizer_overrides_installed_glyph() {
        let requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let mut fonts = test_fonts().with_glyph_rasterizer(priority_rasterizer_for("…", &requests));
        assert!(fonts.has_glyph(&FontFamily::Proportional, '…'));

        let galley = layout_simple(&mut fonts, "a…b");

        assert_eq!(
            glyph_summary(&galley),
            [('a', false, true), ('…', true, true), ('b', false, true)]
        );
        let clusters: Vec<_> = requests
            .lock()
            .iter()
            .map(|(cluster, _)| cluster.clone())
            .collect();
        assert_eq!(clusters, ["a", "…", "b"], "Asked about every cluster");
    }

    #[test]
    #[cfg(feature = "default_fonts")] // Needs `glyph_summary`
    fn priority_rasterizer_miss_falls_through_to_font_before_fallback() {
        let priority_requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let fallback_requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let mut fonts = test_fonts()
            .with_glyph_rasterizer(priority_rasterizer_for("never", &priority_requests))
            .with_glyph_rasterizer(recording_rasterizer(
                &fallback_requests,
                Some(color_raster_glyph()),
            ));

        let galley = layout_simple(&mut fonts, "a한");

        // 'a' comes from the font, '한' from the fallback:
        assert_eq!(
            glyph_summary(&galley),
            [('a', false, true), ('한', true, true)]
        );
        assert_eq!(priority_requests.lock().len(), 2);
        assert_eq!(
            *fallback_requests.lock(),
            [("한".to_owned(), FontFamily::Proportional)],
            "The fallback should only see what the fonts lack"
        );
    }

    #[test]
    fn rasterizers_are_asked_in_order_until_one_succeeds() {
        let first_requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let second_requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let third_requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let mut fonts = test_fonts()
            .with_glyph_rasterizer(recording_rasterizer(&first_requests, None))
            .with_glyph_rasterizer(recording_rasterizer(
                &second_requests,
                Some(white_raster_glyph()),
            ))
            .with_glyph_rasterizer(recording_rasterizer(
                &third_requests,
                Some(white_raster_glyph()),
            ));

        let galley = layout_simple(&mut fonts, "한");

        assert!(!galley.rows[0].row.glyphs[0].uv_rect.is_nothing());
        assert_eq!(first_requests.lock().len(), 1);
        assert_eq!(second_requests.lock().len(), 1);
        assert_eq!(
            third_requests.lock().len(),
            0,
            "The second one already succeeded"
        );
    }

    #[test]
    #[cfg(feature = "default_fonts")] // Needs `glyph_summary`
    fn priority_rasterizer_keeps_one_glyph_per_char() {
        let requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let family = "👨\u{200D}👩\u{200D}👧";
        let mut fonts =
            test_fonts().with_glyph_rasterizer(priority_rasterizer_for(family, &requests));

        let galley = layout_simple(&mut fonts, family);

        let summary = glyph_summary(&galley);
        assert_eq!(summary.len(), family.chars().count());
        assert_eq!(summary[0], ('👨', true, true));
        assert!(summary[1..].iter().all(|(_, _, has_pixels)| !has_pixels));
    }

    #[test]
    fn overflow_character_uses_priority_rasterizer() {
        let requests = Arc::new(crate::mutex::Mutex::new(Vec::new()));
        let mut fonts = test_fonts().with_glyph_rasterizer(priority_rasterizer_for("…", &requests));

        let mut job = LayoutJob::simple(
            "Hello wide world".to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        job.wrap = TextWrapping::truncate_at_width(40.0);
        let galley = layout(&mut fonts, 1.0, Arc::new(job));

        let glyphs = &galley.rows[0].row.glyphs;
        let last = &glyphs[glyphs.len() - 1];
        assert_eq!(last.chr, '…');
        assert!(last.is_color, "Should come from the priority rasterizer");
        assert!(!last.uv_rect.is_nothing());
    }

    #[test]
    fn test_zero_max_width() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();
        let mut layout_job = LayoutJob::single_section("W".into(), TextFormat::default());
        layout_job.wrap.max_width = 0.0;
        let galley = layout(&mut fonts, pixels_per_point, layout_job.into());
        assert_eq!(galley.rows.len(), 1);
    }

    #[test]
    fn test_truncate_with_newline() {
        // No matter where we wrap, we should be appending the newline character.

        let pixels_per_point = 1.0;

        let mut fonts = test_fonts();
        let text_format = TextFormat {
            font_id: FontId::monospace(12.0),
            ..Default::default()
        };

        for text in ["Hello\nworld", "\nfoo"] {
            for break_anywhere in [false, true] {
                for max_width in [0.0, 5.0, 10.0, 20.0, f32::INFINITY] {
                    let mut layout_job =
                        LayoutJob::single_section(text.into(), text_format.clone());
                    layout_job.wrap.max_width = max_width;
                    layout_job.wrap.max_rows = 1;
                    layout_job.wrap.break_anywhere = break_anywhere;

                    let galley = layout(&mut fonts, pixels_per_point, layout_job.into());

                    assert!(galley.elided);
                    assert_eq!(galley.rows.len(), 1);
                    let row_text = galley.rows[0].text();
                    assert!(
                        row_text.ends_with('…'),
                        "Expected row to end with `…`, got {row_text:?} when line-breaking the text {text:?} with max_width {max_width} and break_anywhere {break_anywhere}.",
                    );
                }
            }
        }

        {
            let mut layout_job = LayoutJob::single_section("Hello\nworld".into(), text_format);
            layout_job.wrap.max_width = 50.0;
            layout_job.wrap.max_rows = 1;
            layout_job.wrap.break_anywhere = false;

            let galley = layout(&mut fonts, pixels_per_point, layout_job.into());

            assert!(galley.elided);
            assert_eq!(galley.rows.len(), 1);
            let row_text = galley.rows[0].text();
            assert_eq!(row_text, "Hello…");
        }
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    // No bundled font has CJK glyphs, so the line breaks depend on
    // the width of the `.notdef` glyph of the primary font.
    fn test_cjk() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();
        let mut layout_job = LayoutJob::single_section(
            "日本語とEnglishの混在した文章".into(),
            TextFormat::default(),
        );
        layout_job.wrap.max_width = 90.0;
        let galley = layout(&mut fonts, pixels_per_point, layout_job.into());
        assert_eq!(
            galley.rows.iter().map(|row| row.text()).collect::<Vec<_>>(),
            vec!["日本語とEnglishの混", "在した文章"]
        );
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    // No bundled font has CJK glyphs, so the line breaks depend on
    // the width of the `.notdef` glyph of the primary font.
    fn test_pre_cjk() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();
        let mut layout_job = LayoutJob::single_section(
            "日本語とEnglishの混在した文章".into(),
            TextFormat::default(),
        );
        layout_job.wrap.max_width = 110.0;
        let galley = layout(&mut fonts, pixels_per_point, layout_job.into());
        assert_eq!(
            galley.rows.iter().map(|row| row.text()).collect::<Vec<_>>(),
            vec!["日本語とEnglishの混在した", "文章"]
        );
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn test_no_break_spaces() {
        let row_texts = |text: &str| {
            let mut fonts = test_fonts();
            let mut layout_job = LayoutJob::single_section(text.into(), TextFormat::default());
            layout_job.wrap.max_width = 90.0;
            let galley = layout(&mut fonts, 1.0, layout_job.into());
            galley.rows.iter().map(|row| row.text()).collect::<Vec<_>>()
        };

        assert_eq!(
            row_texts("Sum: 123\u{2009}456\u{2009}789"),
            vec!["Sum: 123\u{2009}456\u{2009}", "789"]
        );
        for no_break_space in ['\u{00A0}', '\u{2007}', '\u{202F}'] {
            let number = format!("123{no_break_space}456{no_break_space}789");
            assert_eq!(
                row_texts(&format!("Sum: {number}")),
                vec!["Sum: ".to_owned(), number]
            );
        }
    }

    #[test]
    fn test_truncate_width() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();
        let mut layout_job =
            LayoutJob::single_section("# DNA\nMore text".into(), TextFormat::default());
        layout_job.wrap.max_width = f32::INFINITY;
        layout_job.wrap.max_rows = 1;
        layout_job.round_output_to_gui = false;
        let galley = layout(&mut fonts, pixels_per_point, layout_job.into());
        assert!(galley.elided);
        assert_eq!(
            galley.rows.iter().map(|row| row.text()).collect::<Vec<_>>(),
            vec!["# DNA…"]
        );
        let row = &galley.rows[0];
        assert_eq!(row.pos, Pos2::ZERO);
        assert_eq!(row.rect().max.x, row.glyphs.last().unwrap().max_x());
    }

    #[test]
    fn test_truncate_with_pixels_per_point() {
        let mut fonts = test_fonts();

        for pixels_per_point in [
            0.33, 0.5, 0.67, 1.0, 1.25, 1.33, 1.5, 1.75, 2.0, 3.0, 4.0, 5.0,
        ] {
            for ch in ['W', 'A', 'n', 't', 'i'] {
                let target_width = 50.0;
                let text = (0..20).map(|_| ch).collect::<String>();

                let mut job = LayoutJob::single_section(text, TextFormat::default());
                job.wrap.max_width = target_width;
                job.wrap.max_rows = 1;
                let elided_galley = layout(&mut fonts, pixels_per_point, job.into());
                assert!(elided_galley.elided);

                let test_galley = layout(
                    &mut fonts,
                    pixels_per_point,
                    Arc::new(LayoutJob::single_section(
                        iter::chain(
                            (0..elided_galley.rows[0].char_count_excluding_newline().0).map(|_| ch),
                            iter::once('…'),
                        )
                        .collect::<String>(),
                        TextFormat::default(),
                    )),
                );

                assert!(elided_galley.size().x >= 0.0);
                assert!(elided_galley.size().x <= target_width);
                assert!(test_galley.size().x > target_width);
            }
        }
    }

    #[test]
    fn test_empty_row() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();

        let font_id = FontId::default();
        let family = fonts.family_key(&font_id.family);
        let font_height = fonts
            .family_metrics(
                family,
                pixels_per_point,
                font_id.size,
                &VariationCoords::default(),
            )
            .row_height;

        let job = LayoutJob::simple(String::new(), font_id, Color32::WHITE, f32::INFINITY);

        let galley = layout(&mut fonts, pixels_per_point, job.into());

        assert_eq!(galley.rows.len(), 1, "Expected one row");
        assert_eq!(
            galley.rows[0].row.glyphs.len(),
            0,
            "Expected no glyphs in the empty row"
        );
        assert_eq!(
            galley.size(),
            Vec2::new(0.0, font_height.round()),
            "Unexpected galley size"
        );
        assert_eq!(
            galley.intrinsic_size(),
            Vec2::new(0.0, font_height.round()),
            "Unexpected intrinsic size"
        );
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn test_end_with_newline() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();

        let font_id = FontId::default();
        let family = fonts.family_key(&font_id.family);
        let font_height = fonts
            .family_metrics(
                family,
                pixels_per_point,
                font_id.size,
                &VariationCoords::default(),
            )
            .row_height;

        let job = LayoutJob::simple("Hi!\n".to_owned(), font_id, Color32::WHITE, f32::INFINITY);

        let galley = layout(&mut fonts, pixels_per_point, job.into());

        assert_eq!(galley.rows.len(), 2, "Expected two rows");
        assert_eq!(
            galley.rows[1].row.glyphs.len(),
            0,
            "Expected no glyphs in the empty row"
        );
        assert_eq!(
            galley.size().round(),
            Vec2::new(17.0, font_height.round() * 2.0),
            "Unexpected galley size"
        );
        assert_eq!(
            galley.intrinsic_size().round(),
            Vec2::new(17.0, font_height.round() * 2.0),
            "Unexpected intrinsic size"
        );
    }

    #[test]
    fn test_valign_with_custom_line_height() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();

        let font_id = FontId::default();
        let family = fonts.family_key(&font_id.family);
        let font_height = fonts
            .family_metrics(
                family,
                pixels_per_point,
                font_id.size,
                &VariationCoords::default(),
            )
            .row_height;
        let extra_height = 20.0;
        let line_height = (font_height + extra_height).round();
        let free_space = line_height - font_height;

        // Row height, and y-position of the last glyph (in the last section):
        let mut glyph_y = |sections: &[(Option<f32>, Align)]| {
            let mut job = LayoutJob::default();
            for &(line_height, valign) in sections {
                job.append(
                    "Hello",
                    0.0,
                    TextFormat {
                        font_id: font_id.clone(),
                        line_height,
                        valign,
                        ..Default::default()
                    },
                );
            }
            let galley = layout(&mut fonts, pixels_per_point, job.into());
            assert_eq!(galley.rows.len(), 1);
            let glyph = galley.rows[0].row.glyphs.last().unwrap();
            (galley.size().y, glyph.pos.y)
        };

        let (default_height, baseline_y) = glyph_y(&[(None, Align::default())]);
        assert_eq!(default_height, font_height.round());

        // A custom line height always centers the text, regardless of `valign`
        // (including the default `valign`):
        for valign in [
            TextFormat::default().valign,
            Align::TOP,
            Align::Center,
            Align::BOTTOM,
        ] {
            let (height, y) = glyph_y(&[(Some(line_height), valign)]);
            assert_eq!(
                height, line_height,
                "Row should have the custom line height"
            );
            assert!(
                (y - baseline_y - 0.5 * free_space).abs() <= 1.0,
                "{valign:?}: text should be centered in the line: baseline_y={baseline_y}, y={y}, free_space={free_space}"
            );
        }

        // `valign` still governs how a section without a custom line height
        // is placed within a taller row:
        let tall = (Some(line_height), Align::Center);
        let (_, top) = glyph_y(&[tall, (None, Align::TOP)]);
        let (_, center) = glyph_y(&[tall, (None, Align::Center)]);
        let (_, bottom) = glyph_y(&[tall, (None, Align::BOTTOM)]);
        assert!((top - baseline_y).abs() <= 1.0, "top={top}");
        assert!(
            (center - top - 0.5 * free_space).abs() <= 1.0,
            "top={top}, center={center}, free_space={free_space}"
        );
        assert!(
            (bottom - top - free_space).abs() <= 1.0,
            "top={top}, bottom={bottom}, free_space={free_space}"
        );
    }

    #[test]
    fn test_combining_diacritics() {
        // ɔ̃ = U+0254 (LATIN SMALL LETTER OPEN O) + U+0303 (COMBINING TILDE)
        // With text shaping, the combining tilde should NOT produce a separate
        // advance — it should be positioned above ɔ via GPOS anchors.
        // Note: the default fonts don't contain U+0254, so the `.notdef` glyph
        // is used. The key test is that the combining mark does NOT add extra width.
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();

        let job_combined = LayoutJob::simple(
            "ɔ\u{0303}".to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley_combined = layout(&mut fonts, pixels_per_point, job_combined.into());

        let job_base = LayoutJob::simple(
            "ɔ".to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley_base = layout(&mut fonts, pixels_per_point, job_base.into());

        let width_combined = galley_combined.size().x;
        let width_base = galley_base.size().x;

        assert!(
            (width_combined - width_base).abs() < 2.0,
            "Combining diacritic should not add significant width. \
             Base width: {width_base}, Combined width: {width_combined}"
        );

        let glyphs = &galley_combined.rows[0].row.glyphs;
        assert!(!glyphs.is_empty(), "Expected at least 1 glyph for ɔ̃");
    }

    #[test]
    fn test_shaping_basic_latin() {
        // Basic test: shaped Latin text should produce the same number of glyphs as characters.
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();

        let job = LayoutJob::simple(
            "Hello".to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley = layout(&mut fonts, pixels_per_point, job.into());

        assert_eq!(galley.rows.len(), 1);
        assert_eq!(galley.rows[0].row.glyphs.len(), 5);
        assert!(galley.size().x > 0.0);
    }

    #[test]
    fn test_shaping_empty_string() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();

        let job = LayoutJob::simple(
            String::new(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley = layout(&mut fonts, pixels_per_point, job.into());

        assert_eq!(galley.rows.len(), 1);
        assert_eq!(galley.rows[0].row.glyphs.len(), 0);
    }

    #[test]
    fn test_shaping_multiple_newlines() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();

        let job = LayoutJob::simple(
            "A\n\nB".to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley = layout(&mut fonts, pixels_per_point, job.into());

        assert_eq!(galley.rows.len(), 3, "Expected 3 rows for 'A\\n\\nB'");
        assert_eq!(galley.rows[0].row.glyphs.len(), 1); // "A"
        assert_eq!(galley.rows[1].row.glyphs.len(), 0); // empty line
        assert_eq!(galley.rows[2].row.glyphs.len(), 1); // "B"
    }

    #[test]
    fn test_shaping_mixed_font_fallback() {
        // Text with both Latin and emoji should work without panicking,
        // even though they use different font faces.
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();

        let job = LayoutJob::simple(
            "Hi 🎉 bye".to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley = layout(&mut fonts, pixels_per_point, job.into());

        assert_eq!(galley.rows.len(), 1);
        // "Hi " (3) + "🎉" (1) + " bye" (4) = at least 8 glyphs
        assert!(
            galley.rows[0].row.glyphs.len() >= 8,
            "Expected >= 8 glyphs, got {}",
            galley.rows[0].row.glyphs.len()
        );
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn test_gpos_kerning() {
        // GPOS kerning: pairs like "AV", "VA", "AT" should be tighter than
        // the sum of individual character widths. Without text shaping, egui
        // only uses the legacy `kern` table, so these pairs had diff ≈ 0.
        // With harfrust, GPOS kerning applies proper negative adjustments.
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();
        let font_id = FontId::proportional(14.0);

        for pair in ["AV", "VA", "AT"] {
            let (pair_w, _, _) = measure_text(&mut fonts, pair, &font_id, pixels_per_point);
            let chars: Vec<char> = pair.chars().collect();
            let (w1, _, _) = measure_text(
                &mut fonts,
                &chars[0].to_string(),
                &font_id,
                pixels_per_point,
            );
            let (w2, _, _) = measure_text(
                &mut fonts,
                &chars[1].to_string(),
                &font_id,
                pixels_per_point,
            );
            let sum = w1 + w2;
            let kern_adjustment = sum - pair_w;

            assert!(
                kern_adjustment > 0.5,
                "GPOS kerning for '{pair}': expected pair to be noticeably tighter \
                 than sum of individuals. pair_width={pair_w:.2}, sum={sum:.2}, \
                 kern_adjustment={kern_adjustment:.2} (should be > 0.5)",
            );
        }
    }

    /// Regression test for <https://github.com/emilk/egui/issues/8087>.
    ///
    /// Multi-codepoint grapheme clusters (flag emojis, combining marks) must
    /// produce exactly as many glyphs as characters so that cursor positioning
    /// and text selection remain correct.
    #[test]
    fn test_grapheme_cluster_glyph_count() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();
        let font_id = FontId::default();

        // Each test case: (input text, expected char count)
        let cases: &[(&str, usize)] = &[
            // Flag emoji: two Regional Indicator codepoints → one visual glyph
            ("\u{1F1EF}\u{1F1F5}", 2), // 🇯🇵
            // Flag surrounded by ASCII
            ("A\u{1F1EB}\u{1F1F7}B", 4), // A🇫🇷B
            // Base char + combining acute accent
            ("e\u{0301}", 2), // é as decomposed
            // Multiple combining marks
            ("o\u{0302}\u{0323}", 3), // ộ
            // Plain ASCII (sanity check)
            ("Hello", 5),
        ];

        for &(text, expected_chars) in cases {
            let job = LayoutJob::simple(
                text.to_owned(),
                font_id.clone(),
                Color32::WHITE,
                f32::INFINITY,
            );
            let galley = layout(&mut fonts, pixels_per_point, job.into());

            let total_glyphs: usize = galley.rows.iter().map(|r| r.row.glyphs.len()).sum();

            assert_eq!(
                total_glyphs,
                expected_chars,
                "Glyph count mismatch for {text:?}: \
                 expected {expected_chars} glyphs (one per char), got {total_glyphs}. \
                 Glyphs: {:?}",
                galley.rows[0]
                    .row
                    .glyphs
                    .iter()
                    .map(|g| (g.chr, g.advance_width))
                    .collect::<Vec<_>>(),
            );

            // Verify that Row::text() reconstructs the input text.
            let row_text: String = galley.rows.iter().map(|r| r.text()).collect();
            assert_eq!(row_text, text, "Row::text() mismatch for {text:?}");

            // Verify cursor round-trip: end cursor index == char count.
            assert_eq!(
                galley.end().index.0,
                expected_chars,
                "Galley::end().index mismatch for {text:?}",
            );
        }
    }

    /// Verify that cursor positioning round-trips correctly for text
    /// containing multi-codepoint grapheme clusters (regression test for #8087).
    #[test]
    fn test_grapheme_cluster_cursor_roundtrip() {
        let pixels_per_point = 1.0;
        let mut fonts = test_fonts();
        let font_id = FontId::default();

        // "A" + flag emoji (2 codepoints) + "B" = 4 chars
        let text = "A\u{1F1EF}\u{1F1F5}B";
        let job = LayoutJob::simple(
            text.to_owned(),
            font_id.clone(),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley = layout(&mut fonts, pixels_per_point, job.into());

        // Walking through every cursor index should produce valid positions.
        for i in 0..=galley.end().index.0 {
            let cursor = CCursor {
                index: CharIndex(i),
                prefer_next_row: false,
            };
            let rect = galley.pos_from_cursor(cursor);
            assert!(
                rect.is_finite(),
                "pos_from_cursor returned non-finite rect for index {i}",
            );

            // Round-trip: position → cursor → position should be stable.
            let cursor2 = galley.cursor_from_pos(Vec2::new(rect.center().x, rect.center().y));
            let rect2 = galley.pos_from_cursor(cursor2);
            assert!(
                (rect.min.x - rect2.min.x).abs() < 1.0,
                "Cursor round-trip unstable at index {i}: \
                 first={}, second={}, cursor2.index={}",
                rect.min.x,
                rect2.min.x,
                cursor2.index,
            );
        }
    }

    /// The bundled fonts have no Hebrew, so these glyphs are `.notdef`;
    /// levels, order, glyph count and cursor geometry do not depend on that.
    #[test]
    fn bidi_text_keeps_one_glyph_per_char_in_logical_order() {
        let mut fonts = test_fonts();
        for text in ["שלום 42 עולם", "abc אבג 12", "אב", "١٢٣ עברית"] {
            let galley = layout_simple(&mut fonts, text);
            let row = &galley.rows[0].row;
            assert_eq!(row.glyphs.len(), text.chars().count(), "{text:?}");
            assert_eq!(row.text(), text);
            assert_eq!(galley.end().index.0, text.chars().count());
        }
    }

    #[test]
    fn rtl_rows_are_placed_in_visual_order() {
        let mut fonts = test_fonts();
        let x_of = |galley: &Galley, chr: char| {
            galley.rows[0]
                .row
                .glyphs
                .iter()
                .find(|g| g.chr == chr)
                .map(|g| g.pos.x)
                .unwrap_or_else(|| panic!("no glyph for {chr:?}"))
        };

        // A right-to-left paragraph: the first word ends up on the right,
        // and the number inside it still reads left to right.
        let galley = layout_simple(&mut fonts, "אב 12");
        let xs = ['1', '2', ' ', 'ב', 'א'].map(|c| x_of(&galley, c));
        assert!(xs.is_sorted(), "visual order of \"אב 12\": {xs:?}");
        // The space takes the paragraph direction (UAX #9 N1/N2); the digits do not.
        for glyph in &galley.rows[0].row.glyphs {
            assert_eq!(
                glyph.is_rtl(),
                matches!(glyph.chr, 'א' | 'ב' | ' '),
                "{:?}",
                glyph.chr
            );
        }

        // A left-to-right paragraph with a Hebrew word in it:
        // the word is mirrored, the line is not.
        let galley = layout_simple(&mut fonts, "ab אב");
        let xs = ['a', 'b', ' ', 'ב', 'א'].map(|c| x_of(&galley, c));
        assert!(xs.is_sorted(), "visual order of \"ab אב\": {xs:?}");

        // Plain text is untouched:
        let galley = layout_simple(&mut fonts, "ab 12");
        let xs = ['a', 'b', ' ', '1', '2'].map(|c| x_of(&galley, c));
        assert!(xs.is_sorted(), "{xs:?}");
    }

    #[test]
    fn rtl_cursor_sits_on_the_right_side_of_its_glyph() {
        let mut fonts = test_fonts();
        let galley = layout_simple(&mut fonts, "אב");
        let row = &galley.rows[0].row;
        let [alef, bet] = [&row.glyphs[0], &row.glyphs[1]];
        assert!(bet.pos.x < alef.pos.x, "bet is drawn left of alef");
        assert_eq!(row.x_offset(CharIndex(0)), alef.max_x());
        assert_eq!(row.x_offset(CharIndex(1)), bet.max_x());
        assert_eq!(row.x_offset(CharIndex(2)), bet.pos.x);

        for i in 0..=2 {
            let cursor = CCursor {
                index: CharIndex(i),
                prefer_next_row: false,
            };
            let rect = galley.pos_from_cursor(cursor);
            let back = galley.cursor_from_pos(rect.center().to_vec2());
            assert_eq!(back.index.0, i, "cursor round-trip at {i}");
        }
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn arabic_text_is_shaped_by_the_bundled_font() {
        let mut fonts = test_fonts();
        let text = "مرحبا بالعالم";
        let galley = layout_simple(&mut fonts, text);
        let row = &galley.rows[0].row;
        assert_eq!(row.glyphs.len(), text.chars().count());
        assert_eq!(row.text(), text);
        for glyph in &row.glyphs {
            if !glyph.chr.is_whitespace() {
                assert!(
                    !glyph.uv_rect.is_nothing(),
                    "no glyph rendered for {:?}",
                    glyph.chr
                );
            }
            assert!(
                glyph.is_rtl(),
                "Arabic letter {:?} should be RTL",
                glyph.chr
            );
        }

        // Arabic letters are drawn right-to-left: the first letter is the rightmost.
        let x_of = |chr: char| row.glyphs.iter().find(|g| g.chr == chr).unwrap().pos.x;
        assert!(x_of('م') > x_of('ب'), "meem must be right of baa");
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn arabic_ligature_and_marks_keep_one_glyph_per_char() {
        let mut fonts = test_fonts();
        for text in ["لا", "سلام", "الله", "بِسْمِ اللَّهِ", "مرحبا 123 world"]
        {
            let galley = layout_simple(&mut fonts, text);
            let row = &galley.rows[0].row;
            assert_eq!(row.glyphs.len(), text.chars().count(), "{text:?}");
            assert_eq!(row.text(), text, "{text:?}");
        }
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn arabic_cursor_round_trips() {
        let mut fonts = test_fonts();
        for text in ["مرحبا", "لا", "مرحبا بالعالم"] {
            let galley = layout_simple(&mut fonts, text);
            for i in 0..=text.chars().count() {
                let cursor = CCursor {
                    index: CharIndex(i),
                    prefer_next_row: false,
                };
                let rect = galley.pos_from_cursor(cursor);
                let back = galley.cursor_from_pos(rect.center().to_vec2());
                assert_eq!(back.index.0, i, "cursor round-trip at {i} in {text:?}");
            }
        }
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn mixed_arabic_and_latin_are_placed_correctly() {
        let mut fonts = test_fonts();
        let x_of = |galley: &Galley, chr: char| {
            galley.rows[0]
                .row
                .glyphs
                .iter()
                .find(|g| g.chr == chr)
                .unwrap()
                .pos
                .x
        };

        // Right-to-left paragraph (first strong char is Arabic):
        // the Arabic word starts on the right, and "Hello" sits to its left.
        let galley = layout_simple(&mut fonts, "مرحبا Hello");
        assert!(
            x_of(&galley, 'م') > x_of(&galley, 'ا'),
            "meem is right of alef"
        );
        assert!(
            x_of(&galley, 'H') < x_of(&galley, 'ا'),
            "Hello is left of the Arabic word"
        );

        // Left-to-right paragraph: "Hello" stays on the left and Arabic follows it.
        let galley = layout_simple(&mut fonts, "Hello مرحبا");
        assert!(
            x_of(&galley, 'H') < x_of(&galley, 'ا'),
            "Hello is left of the Arabic word"
        );
        assert!(
            x_of(&galley, 'ا') < x_of(&galley, 'م'),
            "the Arabic word is still right-to-left"
        );
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn rtl_paragraph_ending_in_latin_puts_the_end_caret_after_the_latin_run() {
        let mut fonts = test_fonts();
        let text = "مرحبا Hello";
        let galley = layout_simple(&mut fonts, text);
        let row = &galley.rows[0].row;
        let end = CharIndex(text.chars().count());
        let o = row.glyphs.iter().find(|g| g.chr == 'o').expect("Latin o");
        let x_end = row.x_offset(end);
        assert!(
            (x_end - o.max_x()).abs() < 0.01,
            "the end-of-text caret sits at the right edge of the last Latin glyph: {x_end} vs {}",
            o.max_x()
        );
        let meem = row
            .glyphs
            .iter()
            .find(|g| g.chr == 'م')
            .expect("Arabic meem");
        assert!(
            x_end < meem.pos.x,
            "the end-of-text caret is left of the Arabic word ({x_end} vs {})",
            meem.pos.x
        );
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn arabic_harakat_keep_caret_and_selection_geometry() {
        let mut fonts = test_fonts();
        // Meem + damma (a combining mark) + beh:
        let text = "مُب";
        let galley = layout_simple(&mut fonts, text);
        let row = &galley.rows[0].row;
        let chars: Vec<char> = row.glyphs.iter().map(|g| g.chr).collect();
        assert_eq!(
            chars,
            ['م', '\u{064F}', 'ب'],
            "glyphs stay in logical order"
        );

        let (meem, damma, beh) = (&row.glyphs[0], &row.glyphs[1], &row.glyphs[2]);
        assert!(meem.is_rtl() && damma.is_rtl() && beh.is_rtl());
        assert_eq!(damma.advance_width, 0.0, "the mark adds no advance");
        assert!(
            meem.advance_width > 1.0,
            "the base letter keeps its advance"
        );
        assert!(beh.advance_width > 1.0);

        let before_meem = row.x_offset(CharIndex(0));
        let at_damma = row.x_offset(CharIndex(1));
        let before_beh = row.x_offset(CharIndex(2));
        let at_end = row.x_offset(CharIndex(3));

        // The caret before the cluster is on its right edge:
        assert!(
            (before_meem - meem.max_x()).abs() < 0.01,
            "caret before the base is at its right edge: {before_meem} vs {}",
            meem.max_x()
        );
        // A caret position inside the base + mark cluster snaps to the cluster end:
        assert!(
            (at_damma - before_beh).abs() < 0.01,
            "caret at the mark snaps to the end of the cluster: {at_damma} vs {before_beh}"
        );
        // The whole cluster is to the right of the next letter, and the end caret is at its left:
        assert!(before_beh < before_meem);
        assert!(at_end < before_beh);

        let at = |index: usize| CCursor {
            index: CharIndex(index),
            prefer_next_row: false,
        };
        // Visual arrows cross whole clusters, not the mark position:
        assert_eq!(galley.cursor_left_visually(&at(0)).index.0, 2);
        assert_eq!(galley.cursor_right_visually(&at(2)).index.0, 0);
        assert_eq!(galley.cursor_right_visually(&at(0)).index.0, 0);
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn latin_combining_mark_keeps_caret_and_selection_geometry() {
        let mut fonts = test_fonts();
        // e + combining acute accent + x:
        let text = "e\u{0301}x";
        let galley = layout_simple(&mut fonts, text);
        let row = &galley.rows[0].row;
        let chars: Vec<char> = row.glyphs.iter().map(|g| g.chr).collect();
        assert_eq!(chars, ['e', '\u{0301}', 'x']);

        let (base, mark, next) = (&row.glyphs[0], &row.glyphs[1], &row.glyphs[2]);
        assert!(!base.is_rtl() && !mark.is_rtl() && !next.is_rtl());
        assert_eq!(mark.advance_width, 0.0, "the mark adds no advance");
        assert!(base.advance_width > 1.0);

        let before_base = row.x_offset(CharIndex(0));
        let at_mark = row.x_offset(CharIndex(1));
        let before_next = row.x_offset(CharIndex(2));
        assert!((before_base - base.pos.x).abs() < 0.01);
        assert!(
            (at_mark - before_next).abs() < 0.01,
            "caret at the mark snaps to the end of the cluster: {at_mark} vs {before_next}"
        );
        assert!(before_base < before_next);
        // The next letter starts after the base letter:
        assert!(
            next.pos.x >= base.max_x() - 1.0,
            "the next letter starts after the base letter (up to pixel rounding): {:?} vs {:?}",
            next.pos,
            base.pos
        );

        let at = |index: usize| CCursor {
            index: CharIndex(index),
            prefer_next_row: false,
        };
        // Visual arrows skip the mark column:
        assert_eq!(galley.cursor_right_visually(&at(0)).index.0, 2);
        assert_eq!(galley.cursor_left_visually(&at(2)).index.0, 0);

        // A click on either half of the base letter lands on a cluster boundary:
        let center = base.pos.x + base.advance_width * 0.5;
        assert_eq!(
            row.char_at(center - 0.25 * base.advance_width),
            CharIndex(0)
        );
        assert_eq!(
            row.char_at(center + 0.25 * base.advance_width),
            CharIndex(2)
        );
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn arabic_harakat_variants_and_bidi_boundaries() {
        let mut fonts = test_fonts();
        let at = |index: usize| CCursor {
            index: CharIndex(index),
            prefer_next_row: false,
        };

        // Two harakat on one base letter:
        let galley = layout_simple(&mut fonts, "مُّ");
        let row = &galley.rows[0].row;
        let chars: Vec<char> = row.glyphs.iter().map(|g| g.chr).collect();
        assert_eq!(chars, ['م', '\u{064F}', '\u{0651}']);
        let meem = &row.glyphs[0];
        assert!(meem.advance_width > 1.0);
        assert_eq!(row.glyphs[1].advance_width, 0.0);
        assert_eq!(row.glyphs[2].advance_width, 0.0);
        assert!((row.x_offset(CharIndex(0)) - meem.max_x()).abs() < 0.01);
        for column in 1..=3 {
            assert!(
                (row.x_offset(CharIndex(column)) - meem.pos.x).abs() < 0.01,
                "caret at or after the marks is at the cluster end (column {column})"
            );
        }
        assert_eq!(galley.cursor_left_visually(&at(0)).index.0, 3);
        assert_eq!(galley.cursor_right_visually(&at(3)).index.0, 0);

        // Lam + fatha + alef (contextual forms with a mark between letters):
        let galley = layout_simple(&mut fonts, "لَا");
        let row = &galley.rows[0].row;
        let (lam, fatha, alef) = (&row.glyphs[0], &row.glyphs[1], &row.glyphs[2]);
        assert_eq!(fatha.chr, '\u{064E}');
        assert_eq!(fatha.advance_width, 0.0);
        assert!(lam.advance_width > 1.0 && alef.advance_width > 1.0);
        let at_fatha = row.x_offset(CharIndex(1));
        let before_alef = row.x_offset(CharIndex(2));
        assert!((at_fatha - before_alef).abs() < 0.01);
        assert!((row.x_offset(CharIndex(0)) - lam.max_x()).abs() < 0.01);
        assert!((row.x_offset(CharIndex(3)) - alef.pos.x).abs() < 0.01);
        assert_eq!(galley.cursor_left_visually(&at(0)).index.0, 2);
        assert_eq!(galley.cursor_right_visually(&at(2)).index.0, 0);

        // Arabic haraka followed by a Latin letter (mixed right-to-left / left-to-right):
        let galley = layout_simple(&mut fonts, "مُa");
        let row = &galley.rows[0].row;
        let (meem, damma, latin) = (&row.glyphs[0], &row.glyphs[1], &row.glyphs[2]);
        assert_eq!(damma.chr, '\u{064F}');
        assert_eq!(latin.chr, 'a');
        assert!(meem.is_rtl() && damma.is_rtl() && !latin.is_rtl());
        let at_damma = row.x_offset(CharIndex(1));
        let before_latin = row.x_offset(CharIndex(2));
        assert!(
            (at_damma - before_latin).abs() < 0.01,
            "mark snaps to the end of the cluster at the bidi boundary"
        );
        assert!((row.x_offset(CharIndex(0)) - meem.max_x()).abs() < 0.01);
        assert!((row.x_offset(CharIndex(3)) - latin.max_x()).abs() < 0.01);
        // Visual arrows skip the mark column in mixed text too:
        assert_eq!(galley.cursor_left_visually(&at(0)).index.0, 3);
        assert_eq!(galley.cursor_right_visually(&at(2)).index.0, 3);
        assert_eq!(galley.cursor_right_visually(&at(3)).index.0, 0);

        // A click inside the Arabic base letter lands on a cluster boundary:
        let center = meem.pos.x + meem.advance_width * 0.5;
        assert_eq!(
            row.char_at(center - 0.25 * meem.advance_width),
            CharIndex(2)
        );
        assert_eq!(
            row.char_at(center + 0.25 * meem.advance_width),
            CharIndex(0)
        );
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn visual_arrows_across_rows() {
        let at = |index: usize, prefer_next_row: bool| CCursor {
            index: CharIndex(index),
            prefer_next_row,
        };

        // Soft-wrapped rows have no newline character between them:
        let mut fonts = test_fonts();
        let job = LayoutJob::simple(
            "aaa bbb ccc".to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            40.0,
        );
        let galley = layout(&mut fonts, 1.0, Arc::new(job));
        assert!(galley.rows.len() >= 2, "the text wraps onto several rows");
        let first_row_end = galley.rows[0].row.char_count_excluding_newline().0;
        assert!(!galley.rows[0].ends_with_newline, "soft wrap");

        let right = galley.cursor_right_visually(&at(first_row_end, false));
        assert_eq!(right.index.0, first_row_end, "does not skip a character");
        assert_eq!(
            galley.layout_from_cursor(right).row,
            1,
            "moves to the next row"
        );

        let left = galley.cursor_left_visually(&right);
        assert_eq!(left.index.0, first_row_end);
        assert_eq!(
            galley.layout_from_cursor(left).row,
            0,
            "moves to the previous row"
        );

        // Hard-wrapped rows have a newline character between them:
        let mut fonts = test_fonts();
        let job = LayoutJob::simple(
            "abc\nabc".to_owned(),
            FontId::proportional(14.0),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley = layout(&mut fonts, 1.0, Arc::new(job));
        assert_eq!(galley.rows.len(), 2);
        assert!(galley.rows[0].ends_with_newline);
        let first_row_end = galley.rows[0].row.char_count_excluding_newline().0;

        let right = galley.cursor_right_visually(&at(first_row_end, false));
        assert_eq!(
            right.index.0,
            first_row_end + 1,
            "skips the newline character"
        );
        assert_eq!(galley.layout_from_cursor(right).row, 1);

        let left = galley.cursor_left_visually(&right);
        assert_eq!(left.index.0, first_row_end);
        assert_eq!(galley.layout_from_cursor(left).row, 0);
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn visual_arrow_movement_in_rtl_text() {
        let mut fonts = test_fonts();
        let galley = layout_simple(&mut fonts, "مرحبا");
        let at = |i: usize| CCursor {
            index: CharIndex(i),
            prefer_next_row: false,
        };
        // Logical start is on the right; moving left goes to the next logical char.
        assert_eq!(galley.cursor_left_visually(&at(0)).index.0, 1);
        assert_eq!(galley.cursor_right_visually(&at(1)).index.0, 0);
        // At the visual edges of a single-line RTL text, the cursor stays put.
        assert_eq!(galley.cursor_left_visually(&at(5)).index.0, 5);
        assert_eq!(galley.cursor_right_visually(&at(0)).index.0, 0);
        // In left-to-right text, visual movement equals logical movement.
        let galley = layout_simple(&mut fonts, "abc");
        assert_eq!(galley.cursor_left_visually(&at(2)).index.0, 1);
        assert_eq!(galley.cursor_right_visually(&at(1)).index.0, 2);
    }

    #[test]
    #[cfg(feature = "default_fonts")]
    fn visual_arrows_cross_a_bidi_boundary_where_two_stops_share_one_x() {
        let mut fonts = test_fonts();
        let text = "א a";
        let mut job = LayoutJob::simple(
            text.to_owned(),
            FontId::default(),
            Color32::WHITE,
            f32::INFINITY,
        );
        job.direction = TextDirection::LeftToRight;
        let galley = layout(&mut fonts, 1.0, job.into());
        let row = &galley.rows[0].row;
        let at = |i: usize| CCursor {
            index: CharIndex(i),
            prefer_next_row: false,
        };

        // In a left-to-right line the caret before the Hebrew letter (logical 0)
        // and the caret after it (logical 1) share the same x:
        assert!(
            (row.x_offset(CharIndex(0)) - row.x_offset(CharIndex(1))).abs() < 0.01,
            "the two stops should share one x: {} vs {}",
            row.x_offset(CharIndex(0)),
            row.x_offset(CharIndex(1))
        );

        // ArrowRight still steps past the Hebrew letter, and ArrowLeft steps back:
        assert_eq!(galley.cursor_right_visually(&at(0)).index.0, 1);
        assert_eq!(galley.cursor_left_visually(&at(1)).index.0, 0);
        // The arrows move on both sides of the shared stop:
        assert_eq!(galley.cursor_right_visually(&at(1)).index.0, 2);
        assert_eq!(galley.cursor_left_visually(&at(2)).index.0, 1);
        assert_eq!(galley.cursor_right_visually(&at(2)).index.0, 3);
    }

    #[cfg(feature = "default_fonts")]
    fn measure_text(
        fonts: &mut FontsImpl,
        text: &str,
        font_id: &FontId,
        pixels_per_point: f32,
    ) -> (f32, usize, Vec<(char, f32)>) {
        let job = LayoutJob::simple(
            text.to_owned(),
            font_id.clone(),
            Color32::WHITE,
            f32::INFINITY,
        );
        let galley = layout(fonts, pixels_per_point, job.into());
        let glyphs = &galley.rows[0].row.glyphs;
        let details: Vec<_> = glyphs.iter().map(|g| (g.chr, g.advance_width)).collect();
        (galley.size().x, glyphs.len(), details)
    }
}
