use crate::*;

/// A path which can be stroked and/or filled (if closed).
///
/// If you want a path of varying width, use [`BandShape`] instead.
#[derive(Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct PathShape {
    /// Filled paths should prefer clockwise order.
    pub points: Vec<Pos2>,

    /// If true, connect the first and last of the points together.
    /// This is required if `fill != TRANSPARENT`.
    pub closed: bool,

    /// Fill is only supported for convex polygons.
    pub fill: Color32,

    /// Color and thickness of the line.
    pub stroke: PathStroke,
    // TODO(emilk): Add texture support either by supplying uv for each point,
    // or by some transform from points to uv (e.g. a callback or a linear transform matrix).
}

impl PathShape {
    /// A line through many points.
    ///
    /// Use [`Shape::line_segment`] instead if your line only connects two points.
    #[inline]
    pub fn line(points: Vec<Pos2>, stroke: impl Into<PathStroke>) -> Self {
        Self {
            points,
            closed: false,
            fill: Default::default(),
            stroke: stroke.into(),
        }
    }

    /// A line that closes back to the start point again.
    #[inline]
    pub fn closed_line(points: Vec<Pos2>, stroke: impl Into<PathStroke>) -> Self {
        Self {
            points,
            closed: true,
            fill: Default::default(),
            stroke: stroke.into(),
        }
    }

    /// A convex polygon with a fill and optional stroke.
    ///
    /// The most performant winding order is clockwise.
    #[inline]
    pub fn convex_polygon(
        points: Vec<Pos2>,
        fill: impl Into<Color32>,
        stroke: impl Into<PathStroke>,
    ) -> Self {
        Self {
            points,
            closed: true,
            fill: fill.into(),
            stroke: stroke.into(),
        }
    }

    /// The visual bounding rectangle (includes stroke width and miter joins).
    #[inline]
    pub fn visual_bounding_rect(&self) -> Rect {
        if self.fill == Color32::TRANSPARENT && self.stroke.is_empty() {
            Rect::NOTHING
        } else {
            Rect::from_points(&self.points).expand(self.max_stroke_extent())
        }
    }

    /// How far the stroke can reach outside [`Self::points`].
    ///
    /// Miter joins at sharp corners reach much further than half the stroke
    /// width: a miter tip is `stroke_radius / cos(turn / 2)` from the corner.
    /// The tessellator culls by this rectangle, so underestimating it makes
    /// strokes disappear near the edge of the clip rect.
    fn max_stroke_extent(&self) -> f32 {
        let stroke_radius = match self.stroke.kind {
            StrokeKind::Middle => 0.5 * self.stroke.width,
            StrokeKind::Inside | StrokeKind::Outside => self.stroke.width,
        };
        if stroke_radius <= 0.0 {
            return 0.0;
        }

        stroke_radius * self.max_miter_factor()
    }

    /// The largest factor by which the miter joins scale the stroke radius
    /// (1.0 if no join extends past the plain radius).
    fn max_miter_factor(&self) -> f32 {
        let points = &self.points;
        let mut max_factor = 1.0_f32;
        let mut previous_direction = None;
        let mut first_direction = None;

        for pair in points.windows(2) {
            let direction = (pair[1] - pair[0]).normalized();
            if !direction.is_finite() || direction == Vec2::ZERO {
                // Repeated point: the stroker reuses the neighboring normal.
                continue;
            }

            if let Some(previous) = previous_direction {
                max_factor = max_factor.max(miter_factor(previous, direction, self.closed));
            } else {
                first_direction = Some(direction);
            }
            previous_direction = Some(direction);
        }

        if self.closed
            && let Some(last) = points.last()
        {
            let closing = (points[0] - *last).normalized();
            if closing.is_finite() && closing != Vec2::ZERO {
                if let Some(previous) = previous_direction {
                    max_factor = max_factor.max(miter_factor(previous, closing, true));
                }
                if let Some(first) = first_direction {
                    max_factor = max_factor.max(miter_factor(closing, first, true));
                }
            }
        }

        max_factor
    }
}

/// How far a miter join reaches, as a factor of the stroke radius.
fn miter_factor(previous: Vec2, next: Vec2, closed: bool) -> f32 {
    let normal = (previous.rot90() + next.rot90()) * 0.5;
    let length_sq = normal.length_sq();

    if !closed && length_sq < 0.5 {
        // Open paths cut off corners sharper than a right angle, and the
        // cut-off points are at most `sqrt(2)` times the radius out.
        return core::f32::consts::SQRT_2;
    }

    let length = length_sq.sqrt();
    if length > 0.0 {
        1.0 / length
    } else {
        // The path doubles back exactly; the stroker has no finite miter.
        f32::INFINITY
    }
}

impl From<PathShape> for Shape {
    #[inline(always)]
    fn from(shape: PathShape) -> Self {
        Self::Path(shape)
    }
}
