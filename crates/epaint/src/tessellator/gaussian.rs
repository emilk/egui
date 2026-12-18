//! Approximate Gaussian blur on rounded rectangle edges with nested contours.

use core::ops::Range;

use emath::{RectTransform, Rot2, lerp};

use crate::{Brush, Color32, Mesh, RoundedRect, Stroke, Vertex, vec2};

/// Edge coverage from 2.4 standard deviations outside to 2.4 inside, in steps of 0.6.
/// Truncate the tails to keep the advertised bounds and meet the solid center exactly.
const COVERAGE: [f32; 9] = [0.0, 0.036, 0.115, 0.274, 0.5, 0.726, 0.885, 0.964, 1.0];

/// Coverage at a signed distance inward from an edge, interpolated between contour samples.
/// This also handles the centerline of a small rectangle and overlapping stroke fades.
fn coverage(inset: f32, width: f32) -> f32 {
    let last = COVERAGE.len() - 1;
    let t = (inset / width + 0.5).clamp(0.0, 1.0) * last as f32;
    let i = (t as usize).min(last - 1);
    lerp(COVERAGE[i]..=COVERAGE[i + 1], t - i as f32)
}

/// Append the snapped outer rectangle, with the stroke extending inward. Sample both
/// stroke edges in one mesh so translucent strips never overlap, even for thin strokes.
/// Stop at the centerline when the shape is narrower than the blur.
pub(super) fn tessellate(
    shape: RoundedRect,
    fill: Color32,
    stroke: Stroke,
    width: f32,
    brush: Option<&Brush>,
    angle: f32,
    out: &mut Mesh,
) {
    let rect = shape.rect();
    if !rect.is_positive()
        || (fill == Color32::TRANSPARENT && stroke.is_empty())
        || !width.is_finite()
    {
        return;
    }

    if let Some(brush) = brush {
        if out.is_empty() {
            out.texture_id = brush.fill_texture_id;
        } else {
            assert_eq!(
                out.texture_id, brush.fill_texture_id,
                "Cannot mix textures in one mesh"
            );
        }
    }

    let half = 0.5 * width;
    let thickness = rect.size().min_elem();
    let limit = 0.5 * thickness;
    let step = width / (COVERAGE.len() - 1) as f32;
    // Ordinary shadows have one edge profile and no overlapping fades. Use the
    // tabulated samples directly, without collecting insets or interpolating coverage.
    if stroke.is_empty() && brush.is_none() && angle == 0.0 && width <= thickness {
        let samples = COVERAGE
            .into_iter()
            .enumerate()
            .map(|(i, opacity)| (i as f32 * step - half, fill.gamma_multiply(opacity)));
        return emit_contours(shape, width, samples, true, out);
    }

    let start = out.vertices.len();
    let mut insets = smallvec::SmallVec::<[f32; 2 * COVERAGE.len() + 1]>::new();
    for i in 0..COVERAGE.len() {
        let inset = i as f32 * step - half;
        insets.push(inset);
        if stroke.width > 0.0 {
            insets.push(inset + stroke.width);
        }
    }
    let overlap = half + stroke.width > limit;
    if overlap {
        // A contour beyond the centerline is a sample of the opposite edge's fade.
        // Reflect it into the near half so both edges share one strip of triangles.
        for inset in &mut insets {
            if *inset > limit {
                *inset = thickness - *inset;
            }
        }
        insets.push(limit);
    }
    if stroke.width > 0.0 || overlap {
        insets.sort_unstable_by(f32::total_cmp);
        insets.dedup();
    }

    let samples = insets.iter().map(|&inset| {
        // Subtract the opposite edge's coverage when the two fades overlap. Otherwise
        // even an arbitrarily thin strip would be at least half opaque at its center.
        let strip = |edge: f32| {
            let near = coverage(inset - edge, width);
            if overlap {
                near - coverage(inset + edge - thickness, width)
            } else {
                near
            }
        };
        let opacity = strip(0.0);
        let tint = if stroke.width > 0.0 && opacity > 0.0 {
            // The stroke occupies the difference between outer and inner coverage.
            let inner = strip(stroke.width).max(0.0);
            stroke
                .color
                .lerp_to_gamma(fill, inner / opacity)
                .gamma_multiply(opacity)
        } else {
            fill.gamma_multiply(opacity)
        };
        (inset, tint)
    });
    emit_contours(shape, width, samples, fill != Color32::TRANSPARENT, out);

    if let Some(brush) = brush {
        // Map before rotating and clamp the fade to the brush's part of the atlas.
        let uv = RectTransform::from_to(rect, brush.uv);
        for vertex in &mut out.vertices[start..] {
            vertex.uv = uv.transform_pos_clamped(vertex.pos);
        }
    }

    if angle != 0.0 {
        let rot = Rot2::from_angle(angle);
        let center = rect.center();
        for vertex in &mut out.vertices[start..] {
            vertex.pos = center + rot * (vertex.pos - center);
        }
    }
}

/// Append clockwise contours in increasing inset order, stopping at the centerline.
/// Both paths share arc sampling and stitching, including collapsed corners.
fn emit_contours(
    shape: RoundedRect,
    width: f32,
    samples: impl ExactSizeIterator<Item = (f32, Color32)>,
    fill_center: bool,
    out: &mut Mesh,
) {
    let (rect, radii) = shape.into_parts();
    let half = 0.5 * width;
    let limit = 0.5 * rect.size().min_elem();
    let n = samples.len();
    // Use the outer radius for every contour. Limiting additional chord error to
    // 1/256 of the blur width keeps the shift below 0.8% coverage at the steepest
    // slope (8 * 0.226). Inner arcs have proportionally smaller errors.
    let corners = [
        (rect.right_bottom(), vec2(1.0, 1.0), radii.se),
        (rect.left_bottom(), vec2(-1.0, 1.0), radii.sw),
        (rect.left_top(), vec2(-1.0, -1.0), radii.nw),
        (rect.right_top(), vec2(1.0, -1.0), radii.ne),
    ];
    let arcs = core::array::from_fn::<_, 4, _>(|i| {
        super::path::quadrant_vertices(corners[i].2 + half, i, width / 256.0)
    });
    let count: usize = arcs.iter().map(|arc| arc.len()).sum();
    out.reserve_vertices(count * n);
    out.reserve_triangles(count * (2 * n - 1));
    let mut outer = None;

    for (i, (inset, tint)) in samples.enumerate() {
        let ring: [Range<u32>; 4] = core::array::from_fn(|j| {
            let (corner, direction, radius) = corners[j];
            let center = corner - direction * radius.max(inset);
            let first = out.vertices.len() as u32;
            if inset >= radius {
                out.vertices.push(Vertex::untextured(center, tint));
            } else {
                for &normal in arcs[j] {
                    let pos = center + (radius - inset) * normal;
                    out.vertices.push(Vertex::untextured(pos, tint));
                }
            }
            first..out.vertices.len() as u32
        });

        if let Some(previous) = &outer {
            connect(previous, &ring, out);
        }
        if inset >= limit {
            break;
        }
        if i == n - 1 && fill_center {
            // The caster can be translucent, so fill the remaining convex polygon too.
            let first = ring[0].start;
            for a in first + 1..ring[3].end - 1 {
                out.add_triangle(first, a, a + 1);
            }
        }
        outer = Some(ring);
    }
}

/// Join clockwise contours, using a fan wherever an inner arc has collapsed to a point.
fn connect(outer: &[Range<u32>; 4], inner: &[Range<u32>; 4], out: &mut Mesh) {
    for i in 0..4 {
        let mut b = inner[i].start;
        for a in outer[i].start..outer[i].end - 1 {
            out.add_triangle(a, a + 1, b);
            if b + 1 < inner[i].end {
                out.add_triangle(b, a + 1, b + 1);
                b += 1;
            }
        }
        // The straight edge to the next corner, including the closing edge.
        let next = (i + 1) % 4;
        out.add_triangle(outer[i].end - 1, outer[next].start, b);
        out.add_triangle(b, outer[next].start, inner[next].start);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        ClippedShape, CornerRadius, Pos2, Primitive, Rect, RectShape, Shadow, StrokeKind,
        Tessellator, TextureId, pos2,
    };

    fn render(shape: &RectShape, scale: f32) -> Mesh {
        let mut mesh = Mesh::default();
        Tessellator::new(scale, Default::default(), [1, 1], vec![])
            .tessellate_rect(shape, &mut mesh);
        mesh
    }

    /// The sign indicates the triangle's winding in screen coordinates.
    fn area(a: Pos2, b: Pos2, c: Pos2) -> f32 {
        let (u, v) = (b - a, c - a);
        0.5 * (u.x * v.y - u.y * v.x)
    }

    #[test]
    fn blur_tolerance_preserves_detail_on_large_or_sharp_corners() {
        use super::super::path::quadrant_vertices;

        for (radius, blur, segments) in [
            (18.0, 0.0, 64),
            (18.0, 1.0, 64),
            (18.0, 24.0, 32),
            (24.0, 24.0, 64),
            (60.0, 24.0, 64),
            (100.0, 24.0, 128),
        ] {
            let tolerance = blur / 256.0;
            let arc = quadrant_vertices(radius, 0, tolerance);
            assert_eq!((arc.len() - 1) * 4, segments);
            if arc.len() < quadrant_vertices(radius, 0, 0.0).len() {
                for pair in arc.windows(2) {
                    let midpoint = (pair[0] + pair[1]) * 0.5;
                    assert!(radius * (1.0 - midpoint.length()) <= tolerance);
                }
            }
        }
    }

    #[test]
    fn direct_fill_samples_match_the_general_path() {
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        let tint = Color32::from_rgba_premultiplied(32, 64, 96, 128);
        for height in [24.0, 32.0, 160.0] {
            let rect = Rect::from_min_size(Pos2::ZERO, vec2(224.0, height));
            let shape = RectShape::filled(rect, 6, tint).with_blur_width(24.0);
            // A texture forces the general path. Only UVs and texture ID should differ.
            let textured = shape.clone().with_texture(TextureId::User(7), uv);
            let direct = render(&shape, 2.0);
            let general = render(&textured, 2.0);
            assert_eq!(direct.vertices.len(), 228);
            assert_eq!(direct.vertices.len(), general.vertices.len());
            assert_eq!(direct.indices, general.indices);
            for (a, b) in core::iter::zip(&direct.vertices, &general.vertices) {
                assert_eq!((a.pos, a.color), (b.pos, b.color));
            }
        }
    }

    #[cfg(feature = "rayon")]
    #[test]
    fn parallel_groups_respect_texture_batches() {
        use crate::{Shape, TessellationOptions};

        let rect = Rect::from_min_size(Pos2::ZERO, vec2(80.0, 16.0));
        let plain = Shape::rect_filled(rect, 2, Color32::BLUE);
        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        let texture = TextureId::User(1);
        let stroke = Stroke::new(3.0, Color32::RED);
        let blurred = |fill, border| {
            RectShape::new(rect, 0, fill, border, StrokeKind::Inside)
                .with_texture(texture, uv)
                .with_blur_width(8.0)
                .into()
        };
        let strip = Rect::from_min_size(Pos2::ZERO, vec2(80.0, 0.25));
        let thin = RectShape::filled(strip, 0, Color32::WHITE).with_texture(texture, uv);
        for (first, second) in [
            (plain.clone(), blurred(Color32::TRANSPARENT, stroke)),
            (Shape::Noop, blurred(Color32::WHITE, stroke)),
            (thin.into(), blurred(Color32::WHITE, Stroke::NONE)),
            (plain, Shape::image(texture, rect, uv, Color32::WHITE)),
        ] {
            // Five children qualify for parallel tessellation, even with nested groups.
            let mut shapes = vec![Shape::Noop; 5];
            shapes[0] = first;
            shapes[1] = Shape::Vec(vec![second]);
            let group = ClippedShape::new(Rect::EVERYTHING, Shape::Vec(shapes));
            let render_group = |parallel_tessellation| {
                let options = TessellationOptions {
                    parallel_tessellation,
                    ..Default::default()
                };
                Tessellator::new(1.0, options, [1, 1], vec![])
                    .tessellate_shapes(vec![group.clone()])
                    .into_iter()
                    .map(|batch| match batch.primitive {
                        Primitive::Mesh(mesh) => mesh,
                        _ => panic!("Expected only rectangle meshes"),
                    })
                    .collect::<Vec<_>>()
            };
            assert_eq!(render_group(true), render_group(false));
        }
    }

    #[test]
    fn transparent_strokes_leave_blurred_fills_intact() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(80.0, 16.0));
        let fill = RectShape::filled(rect, 2, Color32::WHITE).with_blur_width(8.0);
        let expected = render(&fill, 1.0);
        for kind in [StrokeKind::Inside, StrokeKind::Middle, StrokeKind::Outside] {
            let mut shape = fill.clone().with_stroke_kind(kind);
            shape.stroke = Stroke::new(12.0, Color32::TRANSPARENT);
            assert!(render(&shape, 1.0) == expected, "{kind:?} changed the fill");
            assert_eq!(shape.visual_bounding_rect(), fill.visual_bounding_rect());
        }
    }

    #[test]
    fn subpixel_rectangles_retain_coverage_after_snapping() {
        /// Integrate linearly interpolated alpha across the mesh in square points.
        fn covered_area(mesh: &Mesh) -> f32 {
            mesh.triangles()
                .map(|indices| {
                    let vertices = indices.map(|i| mesh.vertices[i as usize]);
                    let [a, b, c] = vertices.map(|v| v.pos);
                    let alpha = vertices.map(|v| f32::from(v.color.a()) / 255.0);
                    area(a, b, c).abs() * alpha.iter().sum::<f32>() / 3.0
                })
                .sum()
        }

        let uv = Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0));
        for size in [vec2(80.0, 0.25), vec2(0.25, 80.0)] {
            let rect = Rect::from_min_size(Pos2::ZERO, size);
            for blur in [8.0, 0.25] {
                let plain = RectShape::filled(rect, 0, Color32::WHITE).with_blur_width(blur);
                for shape in [
                    plain.clone().with_angle(0.47),
                    plain.clone().with_texture(TextureId::User(1), uv),
                    plain,
                ] {
                    for scale in [1.0, 2.0] {
                        let coverage = covered_area(&render(&shape, scale));
                        // Allow for quantization and the rounded ends of the blurred strip.
                        assert!(
                            (coverage - rect.area()).abs() < 0.05 * rect.area(),
                            "{size:?} at {scale}x with blur {blur} covered {coverage} square points"
                        );
                    }
                }
            }
        }
    }

    #[test]
    fn small_blurs_preserve_stroke_antialiasing() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(80.0, 60.0));
        let stroke = RectShape::stroke(rect, 0, (0.25, Color32::WHITE), StrokeKind::Inside);
        let blurred = stroke.clone().with_blur_width(0.25);
        for scale in [1.0, 2.0] {
            // A narrower mesh can fall entirely between adjacent pixel centers.
            assert!(render(&blurred, scale) == render(&stroke, scale));
        }
    }

    #[test]
    fn shadow_matches_gaussian_edge_samples_and_respects_margins() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(100.0, 60.0));
        let shadow = Shadow {
            offset: [-2, 3],
            spread: 2,
            blur: 24,
            color: Color32::from_rgba_premultiplied(64, 32, 16, 128),
        };
        let shape = shadow.as_shape(rect, 7);
        let mesh = render(&shape, 1.0);
        assert_eq!(mesh, render(&shape, 2.0));
        assert_eq!(mesh.calc_bounds(), rect + shadow.margin());
        assert!(mesh.vertices.iter().any(|v| v.color == shadow.color));
        for (distance, opacity) in [
            (-6.0, 0.885),
            (-3.0, 0.726),
            (0.0, 0.5),
            (3.0, 0.274),
            (6.0, 0.115),
            (9.0, 0.036),
            (12.0, 0.0),
        ] {
            let pos = pos2(shape.rect.right() - 9.0, shape.rect.bottom() + distance);
            let color = shadow.color.gamma_multiply(opacity);
            assert!(
                mesh.vertices
                    .iter()
                    .any(|v| v.pos == pos && v.color == color)
            );
        }
        let large = shadow.as_shape(rect.expand(1500.0), 7);
        assert_eq!(mesh.indices, render(&large, 1.0).indices);
    }

    #[test]
    fn nested_contours_cover_the_outline_once_even_when_corners_collapse() {
        let asymmetric = CornerRadius {
            nw: 0,
            ne: 4,
            sw: 12,
            se: 90,
        };
        for size in [
            vec2(1.0, 1.0),
            vec2(80.0, 7.0),
            vec2(24.0, 24.0),
            vec2(80.0, 60.0),
        ] {
            for radius in [CornerRadius::ZERO, asymmetric, CornerRadius::same(60)] {
                let rect = Rect::from_min_size(Pos2::ZERO, size);
                let shape = RectShape::filled(rect, radius, Color32::from_black_alpha(128))
                    .with_blur_width(24.0);
                let mesh = render(&shape, 1.0);
                assert!(mesh.is_valid());
                assert_eq!(mesh.calc_bounds(), shape.visual_bounding_rect());
                let mut total = 0.0;
                for triangle in mesh.triangles() {
                    let [a, b, c] = triangle.map(|i| mesh.vertices[i as usize].pos);
                    let signed = area(a, b, c);
                    assert!(signed >= -0.001);
                    total += signed.abs();
                }
                let mut outline = Vec::new();
                crate::tessellator::path::rounded_rectangle(
                    &mut outline,
                    RoundedRect::new(rect, radius).expand(12.0),
                );
                let expected: f32 = outline
                    .windows(2)
                    .map(|p| area(outline[0], p[0], p[1]))
                    .sum();
                assert!((total - expected).abs() < 0.0001 * expected);
            }
        }
    }

    #[test]
    fn rectangles_match_shadows_at_every_width_and_respect_clipping() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(60.0, 32.0));
        let sharp = RectShape::filled(rect, 6, Color32::BLACK);
        let shadow = Shadow {
            color: Color32::BLACK,
            ..Shadow::NONE
        };
        for blur in [0, 1, 12] {
            let shape = sharp.clone().with_blur_width(f32::from(blur));
            let mesh = render(&shape, 1.0);
            assert_eq!(
                mesh,
                render(&Shadow { blur, ..shadow }.as_shape(rect, 6), 1.0)
            );
            if blur > 0 {
                assert_eq!(mesh.calc_bounds(), shape.visual_bounding_rect());
                assert_eq!(mesh, render(&shape, 2.0));
            }
        }
        let soft = sharp.with_blur_width(12.0);
        let mut tess = Tessellator::new(1.0, Default::default(), [1, 1], vec![]);
        let mut mesh = Mesh::default();
        tess.set_clip_rect(rect.translate(vec2(67.0, 0.0)));
        tess.tessellate_rect(&soft, &mut mesh);
        assert!(mesh.is_empty());
        tess.set_clip_rect(rect.translate(vec2(65.0, 0.0)));
        tess.tessellate_rect(&soft, &mut mesh);
        assert!(!mesh.is_empty());
    }

    #[test]
    fn both_stroke_edges_follow_the_same_gaussian_curve() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(80.0, 60.0));
        for kind in [StrokeKind::Inside, StrokeKind::Middle, StrokeKind::Outside] {
            let shape = RectShape::new(rect, 4, Color32::BLACK, (12.0, Color32::WHITE), kind)
                .with_blur_width(8.0);
            let mesh = render(&shape, 1.0);
            assert_eq!(mesh.calc_bounds(), shape.visual_bounding_rect());
            let edge = shape.visual_bounding_rect().bottom() - 4.0;
            for (y, color) in [
                (edge + 1.0, Color32::WHITE.gamma_multiply(0.274)),
                (edge - 4.0, Color32::WHITE),
                (edge - 13.0, Color32::from_gray(70)),
                (edge - 16.0, Color32::BLACK),
            ] {
                assert!(
                    mesh.vertices
                        .iter()
                        .any(|v| v.pos.y == y && v.color == color),
                    "{kind:?} stroke missing {color:?} at y={y}"
                );
            }
        }

        // The stroke is narrower than the blur. Its two fades overlap, leaving a hollow center.
        let thin = RectShape::stroke(rect, 0, (2.0, Color32::WHITE), StrokeKind::Inside)
            .with_blur_width(16.0);
        let mesh = render(&thin, 1.0);
        assert_eq!(mesh.vertices.iter().map(|v| v.color.a()).max(), Some(58));
        assert!(mesh.triangles().all(|tri| {
            let [a, b, c] = tri.map(|i| mesh.vertices[i as usize].pos);
            !Rect::from_points(&[a, b, c]).contains(rect.center())
        }));
    }

    #[test]
    fn texture_follows_rotation_and_stays_inside_the_atlas_region() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(80.0, 60.0));
        let uv = Rect::from_min_max(pos2(0.25, 0.125), pos2(0.75, 0.5));
        let plain = RectShape::filled(rect, 4, Color32::WHITE).with_blur_width(16.0);
        let texture = TextureId::User(42);
        let shape = plain.clone().with_texture(texture, uv).with_angle(0.7);
        let mesh = render(&shape, 2.0);
        let reference = render(&plain, 2.0);
        assert_eq!(mesh.texture_id, texture);
        assert_eq!(mesh.indices, reference.indices);
        for (v, unrotated) in core::iter::zip(&mesh.vertices, reference.vertices) {
            assert_eq!(v.color, unrotated.color);
            assert!(uv.contains(v.uv));
            let local = rect.clamp(unrotated.pos);
            assert_eq!(v.uv, uv.lerp_inside((local - rect.min) / rect.size()));
            let rotated =
                rect.center() + Rot2::from_angle(shape.angle) * (unrotated.pos - rect.center());
            assert_eq!(v.pos, rotated);
        }
    }

    #[test]
    fn a_textured_fill_does_not_tint_the_stroke() {
        let rect = Rect::from_min_size(Pos2::ZERO, vec2(80.0, 60.0));
        let texture = TextureId::User(42);
        let stroke = Stroke::new(3.0, Color32::RED);
        let shape = RectShape::new(rect, 4, Color32::WHITE, stroke, StrokeKind::Inside)
            .with_blur_width(8.0)
            .with_texture(texture, Rect::from_min_max(Pos2::ZERO, pos2(1.0, 1.0)));
        let clipped = ClippedShape::new(Rect::EVERYTHING, shape);
        let batches = Tessellator::new(1.0, Default::default(), [1, 1], vec![])
            .tessellate_shapes(vec![clipped]);
        assert_eq!(batches.len(), 2);
        let (Primitive::Mesh(image), Primitive::Mesh(outline)) =
            (&batches[0].primitive, &batches[1].primitive)
        else {
            panic!("Expected separate image and stroke meshes");
        };
        assert_eq!(image.texture_id, texture);
        let border = RectShape::stroke(rect, 4, stroke, StrokeKind::Inside).with_blur_width(8.0);
        assert_eq!(outline, &render(&border, 1.0));
    }
}
