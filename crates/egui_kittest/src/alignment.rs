//! Checks the vertical alignment of painted rows.

use std::collections::BTreeMap;

use egui::{
    Color32, FullOutput, Rect,
    emath::{OrderedFloat, TSTransform},
    epaint::Shape,
};

use crate::Harness;

/// Allow rounding of the background and contents to the pixel grid.
const TOLERANCE_PX: f32 = 1.0;

/// Only report rows that already look like they were meant to be centered.
const MAX_OFFSET_POINTS: f32 = 4.0;

/// One visible paint primitive and its bounds in screen space.
struct PaintedShape<'a> {
    shape: &'a Shape,
    bounds: Rect,
}

/// A filled rectangle and the shapes painted directly inside it.
struct Background<'a> {
    bounds: Rect,
    contents: Vec<PaintedShape<'a>>,
}

impl<State> Harness<'_, State> {
    /// Assert that painted rows which appear intended to be vertically centered are centered.
    ///
    /// Call this after running the harness, for example just before taking a snapshot.
    /// It checks the last frame without rendering an image.
    ///
    /// This heuristic looks for a filled rectangle followed by a single row of shapes that
    /// it contains, within the same clip rect. It measures text using its line box.
    /// A lone shape also needs to be nearly centered horizontally.
    ///
    /// # Panics
    /// Panics if all items in such a row are within four points of the background's vertical
    /// center, and any item is off by more than one physical pixel.
    #[track_caller]
    pub fn assert_painted_vertical_alignment(&self) {
        let issues = alignment_issues(self.output());
        assert!(
            issues.is_empty(),
            "Painted rows that are almost vertically centered:\n{}",
            issues.join("\n")
        );
    }
}

/// Collect diagnostics in clip rect and paint order.
pub(crate) fn alignment_issues(output: &FullOutput) -> Vec<String> {
    let mut groups = BTreeMap::new();
    for clipped in &output.shapes {
        let Rect { min, max } = clipped.clip_rect;
        if !clipped.clip_rect.is_positive() {
            continue;
        }
        let key = [min.x, min.y, max.x, max.y].map(OrderedFloat);
        collect_shape(
            &clipped.shape,
            clipped.clip_rect,
            clipped.transform_after_tessellation,
            groups.entry(key).or_default(),
        );
    }

    groups
        .into_values()
        .flatten()
        .filter_map(|background| background.alignment_issue(output.pixels_per_point))
        .collect()
}

/// Assign each shape to the most recently painted enclosing background in its clip group.
fn collect_shape<'a>(
    shape: &'a Shape,
    clip_rect: Rect,
    transform: TSTransform,
    backgrounds: &mut Vec<Background<'a>>,
) {
    let (bounds, is_background) = match shape {
        Shape::Vec(shapes) => {
            for shape in shapes {
                collect_shape(shape, clip_rect, transform, backgrounds);
            }
            return;
        }
        Shape::Noop | Shape::Callback(_) | Shape::Clear(_) => return,
        Shape::Rect(rect) if 0.0 < rect.blur_width => return,
        Shape::Rect(rect)
            if rect.fill != Color32::TRANSPARENT && rect.brush.is_none() && rect.angle == 0.0 =>
        {
            (rect.rect, true)
        }
        Shape::Text(text) if text.galley.is_empty() || text.opacity_factor == 0.0 => return,
        Shape::Text(text) if text.angle == 0.0 => {
            (text.galley.rect.translate(text.pos.to_vec2()), false)
        }
        _ => (shape.visual_bounding_rect(), false),
    };
    let bounds = transform * bounds;
    if !bounds.is_finite() || !bounds.is_positive() || !clip_rect.contains_rect(bounds) {
        return;
    }

    if let Some(background) = backgrounds
        .iter_mut()
        .rev()
        .find(|background| background.bounds != bounds && background.bounds.contains_rect(bounds))
    {
        background.contents.push(PaintedShape { shape, bounds });
    }

    if is_background {
        backgrounds.push(Background {
            bounds,
            contents: Vec::new(),
        });
    }
}

impl Background<'_> {
    /// Describe a nearby row whose items differ from the background's center.
    fn alignment_issue(mut self, pixels_per_point: f32) -> Option<String> {
        if let [item] = self.contents.as_slice()
            && MAX_OFFSET_POINTS < (item.bounds.center().x - self.bounds.center().x).abs()
        {
            return None;
        }

        let center_y = self.bounds.center().y;
        let offset = |item: &PaintedShape<'_>| item.bounds.center().y - center_y;
        let max_offset = self
            .contents
            .iter()
            .map(|item| offset(item).abs())
            .fold(0.0, f32::max);
        if MAX_OFFSET_POINTS < max_offset || max_offset * pixels_per_point <= TOLERANCE_PX {
            return None;
        }

        if self.contents.iter().any(|item| {
            matches!(item.shape, Shape::Text(text) if text.galley.rows.len() != 1 || text.angle != 0.0)
        }) {
            return None;
        }
        self.contents
            .sort_by_key(|item| OrderedFloat(item.bounds.left()));
        if self
            .contents
            .windows(2)
            .any(|pair| pair[1].bounds.left() < pair[0].bounds.right())
        {
            return None;
        }

        let items = self
            .contents
            .iter()
            .map(|item| {
                let dy = offset(item) * pixels_per_point;
                let bounds = item.bounds;
                match item.shape {
                    Shape::Text(text) => {
                        format!("  {dy:+.2} px: text {:?} at {bounds:?}", text.galley.text())
                    }
                    _ => format!("  {dy:+.2} px: shape at {bounds:?}"),
                }
            })
            .collect::<Vec<_>>()
            .join("\n");

        Some(format!("Background {:?}:\n{items}", self.bounds))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn paint_row(ui: &egui::Ui, offset: f32, separate_clip: bool) {
        use egui::{Align2, FontId, pos2, vec2};

        let rect = Rect::from_min_size(pos2(10.0, 10.0), vec2(160.0, 24.0));
        let painter = ui.painter();
        painter.add(Shape::Vec(vec![Shape::rect_filled(
            rect,
            4,
            Color32::BLACK,
        )]));
        painter.text(
            rect.left_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            "A centered label",
            FontId::default(),
            Color32::WHITE,
        );

        let clip = if separate_clip {
            rect
        } else {
            painter.clip_rect()
        };
        painter.with_clip_rect(clip).circle_filled(
            rect.right_center() + vec2(-8.0, offset),
            3.0,
            Color32::WHITE,
        );
    }

    #[test]
    fn reports_near_misses_in_the_same_clip_rect() {
        for (pixels_per_point, offset, separate_clip, expected) in [
            (1.0, 0.0, false, false),
            (1.0, 1.0, false, false),
            (2.0, 1.0, false, true),
            (1.0, 2.0, false, true),
            (1.0, 6.0, false, false),
            (1.0, 2.0, true, false),
        ] {
            let harness = Harness::builder()
                .with_pixels_per_point(pixels_per_point)
                .build_ui(move |ui| paint_row(ui, offset, separate_clip));
            let issues = alignment_issues(harness.output());
            assert_eq!(issues.len(), usize::from(expected), "{issues:?}");
            if let Some(issue) = issues.first() {
                assert!(issue.contains("A centered label"), "{issue}");
                assert!(issue.contains("+2.00 px"), "{issue}");
            }
        }
    }

    #[cfg(feature = "snapshot")]
    #[test]
    fn snapshot_alignment_check_can_be_disabled() {
        use crate::{HarnessBuilder, LazyRenderer, SnapshotError, SnapshotOptions};

        let build = |builder: HarnessBuilder| {
            builder
                .renderer(LazyRenderer::Uninitialized {
                    textures_delta: Default::default(),
                    builder: None,
                })
                .build_ui(|ui| paint_row(ui, 2.0, false))
        };
        let mut harness = build(Harness::builder());
        let options = SnapshotOptions::default();
        for result in [
            harness.try_snapshot("shifted row"),
            harness.try_snapshot_options("shifted row", &options),
        ] {
            assert!(
                matches!(&result, Err(SnapshotError::PaintedVerticalAlignment { name, .. }) if name == "shifted row"),
                "{result:?}"
            );
        }

        let mut harness = build(Harness::builder().with_painted_vertical_alignment_check(false));
        let result = harness.try_snapshot("shifted row");
        assert!(matches!(result, Err(SnapshotError::RenderError { .. })));
    }
}
