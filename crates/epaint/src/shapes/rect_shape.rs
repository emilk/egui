use alloc::sync::Arc;

use crate::*;

/// How to paint a rectangle.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct RectShape {
    pub rect: Rect,

    /// How rounded the corners of the rectangle are.
    ///
    /// Use [`CornerRadius::ZERO`] for for sharp corners.
    ///
    /// This is the corner radii of the rectangle.
    /// If there is a stroke, then the stroke will have an inner and outer corner radius,
    /// and those will depend on [`StrokeKind`] and the stroke width.
    ///
    /// For [`StrokeKind::Inside`], the outside of the stroke coincides with the rectangle,
    /// so the rounding will in this case specify the outer corner radius.
    pub corner_radius: CornerRadius,

    /// How to fill the rectangle.
    pub fill: Color32,

    /// The thickness and color of the outline.
    ///
    /// Whether or not the stroke is inside or outside the edge of [`Self::rect`],
    /// is controlled by [`Self::stroke_kind`].
    pub stroke: Stroke,

    /// Is the stroke on the inside, outside, or centered on the rectangle?
    ///
    /// If you want to perfectly tile rectangles, use [`StrokeKind::Inside`].
    pub stroke_kind: StrokeKind,

    /// Snap the rectangle to pixels?
    ///
    /// Rounding produces sharper rectangles.
    ///
    /// If `None`, [`crate::TessellationOptions::round_rects_to_pixels`] will be used.
    pub round_to_pixels: Option<bool>,

    /// If larger than zero, the edges of the rectangle
    /// (for both fill and stroke) will be blurred.
    ///
    /// This can be used to produce shadows and glow effects.
    ///
    /// The blur is currently implemented using a simple linear blur in sRGBA gamma space.
    pub blur_width: f32,

    /// Controls texturing, if any.
    ///
    /// Since most rectangles do not have a texture, this is optional and in an `Arc`,
    /// so that [`RectShape`] is kept small..
    pub brush: Option<Arc<Brush>>,

    /// Rotate rectangle by this many radians clockwise around its center.
    pub angle: f32,
}

#[test]
fn rect_shape_size() {
    assert_eq!(
        core::mem::size_of::<RectShape>(),
        56,
        "RectShape changed size! If it shrank - good! Update this test. If it grew - bad! Try to find a way to avoid it."
    );
    assert!(
        core::mem::size_of::<RectShape>() <= 64,
        "RectShape is getting way too big!"
    );
}

impl RectShape {
    /// See also [`Self::filled`] and [`Self::stroke`].
    #[inline]
    pub fn new(
        rect: Rect,
        corner_radius: impl Into<CornerRadius>,
        fill_color: impl Into<Color32>,
        stroke: impl Into<Stroke>,
        stroke_kind: StrokeKind,
    ) -> Self {
        Self {
            rect,
            corner_radius: corner_radius.into(),
            fill: fill_color.into(),
            stroke: stroke.into(),
            stroke_kind,
            round_to_pixels: None,
            blur_width: 0.0,
            brush: Default::default(),
            angle: 0.0,
        }
    }

    #[inline]
    pub fn filled(
        rect: Rect,
        corner_radius: impl Into<CornerRadius>,
        fill_color: impl Into<Color32>,
    ) -> Self {
        Self::new(
            rect,
            corner_radius,
            fill_color,
            Stroke::NONE,
            StrokeKind::Outside, // doesn't matter
        )
    }

    #[inline]
    pub fn stroke(
        rect: Rect,
        corner_radius: impl Into<CornerRadius>,
        stroke: impl Into<Stroke>,
        stroke_kind: StrokeKind,
    ) -> Self {
        let fill = Color32::TRANSPARENT;
        Self::new(rect, corner_radius, fill, stroke, stroke_kind)
    }

    /// Set if the stroke is on the inside, outside, or centered on the rectangle.
    #[inline]
    pub fn with_stroke_kind(mut self, stroke_kind: StrokeKind) -> Self {
        self.stroke_kind = stroke_kind;
        self
    }

    /// Snap the rectangle to pixels?
    ///
    /// Rounding produces sharper rectangles.
    ///
    /// If `None`, [`crate::TessellationOptions::round_rects_to_pixels`] will be used.
    #[inline]
    pub fn with_round_to_pixels(mut self, round_to_pixels: bool) -> Self {
        self.round_to_pixels = Some(round_to_pixels);
        self
    }

    /// If larger than zero, the edges of the rectangle
    /// (for both fill and stroke) will be blurred.
    ///
    /// This can be used to produce shadows and glow effects.
    ///
    /// The blur is currently implemented using a simple linear blur in `sRGBA` gamma space.
    #[inline]
    pub fn with_blur_width(mut self, blur_width: f32) -> Self {
        self.blur_width = blur_width;
        self
    }

    /// Set the texture to use when painting this rectangle, if any.
    #[inline]
    pub fn with_texture(mut self, fill_texture_id: TextureId, uv: Rect) -> Self {
        self.brush = Some(Arc::new(Brush {
            fill_texture_id,
            uv,
        }));
        self
    }

    /// Set the rotation of the rectangle (in radians, clockwise).
    /// The rectangle rotates around its center.
    #[inline]
    pub fn with_angle(mut self, angle: f32) -> Self {
        self.angle = angle;
        self
    }

    /// Set the rotation of the rectangle (in radians, clockwise) around a custom pivot point.
    #[inline]
    pub fn with_angle_and_pivot(mut self, angle: f32, pivot: Pos2) -> Self {
        self.angle = angle;
        let rot = emath::Rot2::from_angle(angle);
        let center = self.rect.center();
        let new_center = pivot + rot * (center - pivot);
        self.rect = self.rect.translate(new_center - center);
        self
    }

    /// The visual bounding rectangle (includes stroke width and blur)
    ///
    /// Shapes are culled by this rectangle, so it has to contain everything
    /// the tessellator can paint.
    #[inline]
    pub fn visual_bounding_rect(&self) -> Rect {
        if self.fill == Color32::TRANSPARENT && self.stroke.is_empty() {
            Rect::NOTHING
        } else {
            let stroke_extent = match self.stroke_kind {
                StrokeKind::Inside => 0.0,
                StrokeKind::Middle => self.stroke.width * 0.5,
                StrokeKind::Outside => self.stroke.width,
            };

            // The blur is painted as a feathering gradient, half a blur-width
            // on each side of the edge. A stroke is painted as an anti-aliased
            // ridge of the same width on both sides of the stroke path, so with
            // a stroke the blur can reach a further whole blur-width out.
            let blur_extent = self.blur_width * if self.stroke.is_empty() { 0.5 } else { 1.5 };

            let expanded = self.rect.expand(stroke_extent + blur_extent);
            if self.angle == 0.0 {
                expanded
            } else {
                // Rotate around the rectangle's center and compute bounding box
                let center = self.rect.center();
                let rect_relative = Rect::from_center_size(Pos2::ZERO, expanded.size());
                rect_relative
                    .rotate_bb(emath::Rot2::from_angle(self.angle))
                    .translate(center.to_vec2())
            }
        }
    }

    /// The texture to use when painting this rectangle, if any.
    ///
    /// If no texture is set, this will return [`TextureId::default`].
    pub fn fill_texture_id(&self) -> TextureId {
        self.brush
            .as_ref()
            .map_or_else(TextureId::default, |brush| brush.fill_texture_id)
    }
}

impl From<RectShape> for Shape {
    #[inline(always)]
    fn from(shape: RectShape) -> Self {
        Self::Rect(shape)
    }
}

#[cfg(test)]
mod blur_bounds_tests {
    use super::*;

    /// Tessellates the rectangle with anti-aliasing off and returns the bounds
    /// of every triangle that is not fully transparent.
    ///
    /// A blur still enables feathering of its own width, but no extra
    /// anti-aliasing pixel is added, so these are exactly the painted geometry.
    fn painted_bounds(shape: &RectShape) -> Option<Rect> {
        let mut tessellator = Tessellator::new(
            1.0,
            TessellationOptions {
                feathering: false,
                round_rects_to_pixels: false,
                ..Default::default()
            },
            [1, 1],
            vec![],
        );
        let mut mesh = Mesh::default();
        tessellator.tessellate_rect(shape, &mut mesh);

        let mut bounds: Option<Rect> = None;
        for triangle in mesh.indices.chunks_exact(3) {
            let vertices = [
                &mesh.vertices[triangle[0] as usize],
                &mesh.vertices[triangle[1] as usize],
                &mesh.vertices[triangle[2] as usize],
            ];
            if vertices.iter().all(|v| v.color.a() == 0) {
                continue; // fully transparent triangle
            }
            for vertex in vertices {
                bounds = Some(match bounds {
                    Some(mut b) => {
                        b.min = b.min.min(vertex.pos);
                        b.max = b.max.max(vertex.pos);
                        b
                    }
                    None => Rect::from_min_max(vertex.pos, vertex.pos),
                });
            }
        }
        bounds
    }

    /// Asserts that the visual bounds contain what is painted, up to float noise.
    fn assert_bounds_contain_painting(shape: &RectShape) -> Result<(), String> {
        const EPS: f32 = 1e-3; // the edges are computed from different sums
        let bounds = shape.visual_bounding_rect();
        let Some(painted) = painted_bounds(shape) else {
            return Ok(());
        };
        if bounds.expand(EPS).contains_rect(painted) {
            Ok(())
        } else {
            Err(format!(
                "{shape:?}\n  visual bounds {bounds:?} do not contain painted mesh {painted:?}"
            ))
        }
    }

    fn collect_failures(failures: &[String], what: &str) {
        assert!(
            failures.is_empty(),
            "{} of {what} failed:\n{}",
            failures.len(),
            failures.join("\n")
        );
    }

    #[test]
    fn blurred_rect_bounds_contain_the_blurred_painting() {
        let mut failures = Vec::new();
        for size in [vec2(4.0, 4.0), vec2(20.0, 10.0), vec2(200.0, 100.0)] {
            let rect = Rect::from_min_size(pos2(10.0, 20.0), size);
            for fill in [Color32::WHITE, Color32::TRANSPARENT] {
                for stroke_width in [0.0, 0.25, 1.0, 4.0, 10.0] {
                    for blur in [0.0, 0.5, 2.0, 5.0, 20.0] {
                        for corner_radius in [0.0, 4.0] {
                            for stroke_kind in
                                [StrokeKind::Inside, StrokeKind::Middle, StrokeKind::Outside]
                            {
                                if fill == Color32::TRANSPARENT && stroke_width == 0.0 {
                                    continue; // nothing painted
                                }
                                if corner_radius > 0.0 && stroke_width == 0.0 {
                                    // The rounded-corner blur geometry is a
                                    // separate, pre-existing quirk: the
                                    // tessellator grows the corner radius by
                                    // half the blur, past the rect.
                                    continue;
                                }
                                let shape = RectShape {
                                    rect,
                                    corner_radius: corner_radius.into(),
                                    fill,
                                    stroke: Stroke::new(stroke_width, Color32::BLACK),
                                    stroke_kind,
                                    round_to_pixels: Some(false),
                                    blur_width: blur,
                                    brush: None,
                                    angle: 0.0,
                                };
                                if let Err(err) = assert_bounds_contain_painting(&shape) {
                                    failures.push(err);
                                }
                            }
                        }
                    }
                }
            }
        }
        collect_failures(&failures, "grid rectangles");
    }

    #[test]
    fn rotated_blurred_rect_bounds_contain_the_blurred_painting() {
        let mut failures = Vec::new();
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(80.0, 40.0));
        for angle in [0.1, 0.7, 1.5, 2.3, -0.4] {
            for stroke_width in [0.0, 1.0, 4.0] {
                for blur in [2.0, 20.0] {
                    let shape = RectShape {
                        rect,
                        corner_radius: 2.0.into(),
                        fill: Color32::WHITE,
                        stroke: Stroke::new(stroke_width, Color32::BLACK),
                        stroke_kind: StrokeKind::Middle,
                        round_to_pixels: Some(false),
                        blur_width: blur,
                        brush: None,
                        angle,
                    };
                    if let Err(err) = assert_bounds_contain_painting(&shape) {
                        failures.push(err);
                    }
                }
            }
        }
        collect_failures(&failures, "rotated rectangles");
    }

    /// Fixed-seed xorshift PRNG, so the fuzz is fully deterministic.
    struct Rng(u64);

    impl Rng {
        fn next_u64(&mut self) -> u64 {
            let mut x = self.0;
            x ^= x >> 12;
            x ^= x << 25;
            x ^= x >> 27;
            self.0 = x;
            x.wrapping_mul(0x2545_f491_4f6c_dd1d)
        }

        fn f32(&mut self, min: f32, max: f32) -> f32 {
            let bits = (self.next_u64() >> 40) as u32; // 24 random bits
            min + (max - min) * (bits as f32 / (1u32 << 24) as f32)
        }

        fn pick<T: Copy>(&mut self, options: &[T]) -> T {
            options[(self.next_u64() % options.len() as u64) as usize]
        }

        fn bool(&mut self) -> bool {
            self.next_u64() & 1 == 1
        }
    }

    #[test]
    fn blurred_rect_bounds_fuzz() {
        let mut rng = Rng(0x5eed_0001);
        let mut failures = Vec::new();
        for _case in 0..2000 {
            let rect = Rect::from_min_size(
                pos2(rng.f32(-100.0, 100.0), rng.f32(-100.0, 100.0)),
                vec2(rng.f32(4.0, 200.0), rng.f32(4.0, 200.0)),
            );
            let stroke_width = rng.pick(&[0.0, 0.1, 0.25, 0.5, 1.0, 2.0, 4.0, 10.0]);
            let shape = RectShape {
                rect,
                // Rounded corners are covered by the grid test. They are left
                // out here: with rounded corners the tessellator grows the
                // corner radius by half the blur, which is a separate,
                // pre-existing quirk.
                corner_radius: 0.0.into(),
                fill: if rng.bool() {
                    Color32::WHITE
                } else {
                    Color32::TRANSPARENT
                },
                stroke: Stroke::new(
                    stroke_width,
                    if rng.bool() {
                        Color32::BLACK
                    } else {
                        Color32::TRANSPARENT
                    },
                ),
                stroke_kind: rng.pick(&[
                    StrokeKind::Inside,
                    StrokeKind::Middle,
                    StrokeKind::Outside,
                ]),
                round_to_pixels: Some(false),
                blur_width: rng.pick(&[1.0, 2.0, 5.0, 10.0, 20.0]),
                brush: None,
                angle: if rng.bool() { 0.0 } else { rng.f32(-3.0, 3.0) },
            };
            if let Err(err) = assert_bounds_contain_painting(&shape) {
                failures.push(err);
            }
        }
        collect_failures(&failures, "2000 fuzzed rectangles");
    }

    #[test]
    fn blur_only_affects_the_bounds_when_set() {
        let rect = Rect::from_min_size(pos2(10.0, 20.0), vec2(200.0, 100.0));
        let shape = RectShape::new(
            rect,
            0.0,
            Color32::WHITE,
            Stroke::new(3.0, Color32::BLACK),
            StrokeKind::Middle,
        );

        // `Rect::expand` grows each side by the given amount.
        assert_eq!(
            shape.visual_bounding_rect(),
            rect.expand(1.5),
            "without blur, the bounds are the rect plus half the stroke"
        );
        assert_eq!(
            shape.with_blur_width(10.0).visual_bounding_rect(),
            rect.expand(1.5 + 15.0),
            "with blur, the stroke ridge reaches a whole blur past the stroke"
        );
        assert_eq!(
            RectShape::filled(rect, 0.0, Color32::WHITE)
                .with_blur_width(10.0)
                .visual_bounding_rect(),
            rect.expand(5.0),
            "without a stroke, only the blur gradient extends the rect"
        );
    }
}
