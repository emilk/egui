use crate::{Color32, Pos2, Rect, Shape, Stroke, Vec2};

/// How to paint a circle.
#[derive(Copy, Clone, Debug, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize, serde::Serialize))]
pub struct CircleShape {
    pub center: Pos2,
    pub radius: f32,
    pub fill: Color32,
    pub stroke: Stroke,
}

impl CircleShape {
    #[inline]
    pub fn filled(center: Pos2, radius: f32, fill_color: impl Into<Color32>) -> Self {
        Self {
            center,
            radius,
            fill: fill_color.into(),
            stroke: Default::default(),
        }
    }

    #[inline]
    pub fn stroke(center: Pos2, radius: f32, stroke: impl Into<Stroke>) -> Self {
        Self {
            center,
            radius,
            fill: Default::default(),
            stroke: stroke.into(),
        }
    }

    /// The visual bounding rectangle (includes stroke width)
    pub fn visual_bounding_rect(&self) -> Rect {
        if self.fill == Color32::TRANSPARENT && self.stroke.is_empty() {
            Rect::NOTHING
        } else {
            Rect::from_center_size(
                self.center,
                Vec2::splat(2.0 * (self.radius + self.stroke.width)),
            )
        }
    }
}

impl From<CircleShape> for Shape {
    #[inline(always)]
    fn from(shape: CircleShape) -> Self {
        Self::Circle(shape)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Mesh, TessellationOptions, Tessellator};

    fn tessellate_without_feathering(shape: Shape) -> Rect {
        let mut tessellator = Tessellator::new(
            1.0,
            TessellationOptions {
                // Without feathering, the mesh bounds are the painted bounds.
                feathering: false,
                prerasterized_discs: false,
                ..Default::default()
            },
            [1, 1],
            vec![],
        );
        let mut mesh = Mesh::default();
        tessellator.tessellate_shape(shape, &mut mesh);
        mesh.calc_bounds()
    }

    #[test]
    fn visual_bounding_rect_includes_the_whole_stroke() {
        let radius = 5.0;
        let stroke_width = 4.0;
        let circle = CircleShape::stroke(
            Pos2::new(10.0, 20.0),
            radius,
            Stroke::new(stroke_width, Color32::BLACK),
        );

        // The stroke is painted entirely outside the radius,
        // so the bounds must reach a full stroke width past it:
        let bounds = circle.visual_bounding_rect();
        assert_eq!(
            bounds,
            Rect::from_center_size(circle.center, Vec2::splat(2.0 * (radius + stroke_width)))
        );

        // ...and must contain what the tessellator actually paints:
        let painted = tessellate_without_feathering(Shape::Circle(circle));
        assert!(
            bounds.contains_rect(painted),
            "visual bounds {bounds:?} do not contain the painted bounds {painted:?}"
        );
    }
}
