//! Checks the vertical alignment of painted rows.

use egui::{
    Color32, FullOutput, Rect,
    emath::{OrderedFloat, TSTransform},
    epaint::Shape,
};

use crate::Harness;

/// Content snapped to the pixel grid can be up to half a pixel from the center.
///
/// The margin allows for floating-point error at a fractional `pixels_per_point`.
const TOLERANCE_PX: f32 = 0.5 + 1e-3;

/// Only report rows that already look like they were meant to be centered.
const MAX_OFFSET_POINTS: f32 = 6.0;

/// A lone item must be this close to the horizontal center to count as a centered row.
const MAX_LONE_ITEM_X_OFFSET_POINTS: f32 = 4.0;

/// One visible paint primitive and its bounds in screen space.
struct PaintedShape<'a> {
    shape: &'a Shape,
    bounds: Rect,
    is_background: bool,
}

/// A filled or outlined rectangle and the shapes painted directly inside it.
struct Background<'a> {
    bounds: Rect,

    /// Only shapes clipped to (a part of) this rect can belong to the background.
    clip_rect: Rect,

    contents: Vec<PaintedShape<'a>>,
}

/// One candidate row and the measured offsets of its contents.
#[derive(Debug)]
pub(crate) struct AlignmentIssue {
    pub(crate) bounds: Rect,
    items: String,
}

impl core::fmt::Display for AlignmentIssue {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "Background {:?}:\n{}", self.bounds, self.items)
    }
}

impl<State> Harness<'_, State> {
    /// Assert that painted rows which appear intended to be vertically centered are centered.
    ///
    /// Call this after running the harness, for example just before taking a snapshot.
    /// It checks the last frame without rendering an image.
    ///
    /// This heuristic looks for a filled or outlined rectangle followed by a single row of
    /// shapes that it contains, clipped to (a part of) the same clip rect.
    /// It measures text using its line box.
    /// A lone shape also needs to be nearly centered horizontally.
    /// A row centered in another enclosing rectangle passes.
    ///
    /// # Panics
    /// Panics if all items in such a row are within six points of the background's vertical
    /// center, and any item is off by more than half a physical pixel.
    #[track_caller]
    pub fn assert_painted_vertical_alignment(&self) {
        let issues = alignment_issues(self.output());
        assert!(
            issues.is_empty(),
            "Painted rows that are almost vertically centered:\n{}",
            issues
                .iter()
                .map(ToString::to_string)
                .collect::<Vec<_>>()
                .join("\n")
        );
    }
}

/// Collect diagnostics in paint order.
pub(crate) fn alignment_issues(output: &FullOutput) -> Vec<AlignmentIssue> {
    let mut backgrounds = Vec::new();
    for clipped in &output.shapes {
        if clipped.clip_rect.is_positive() {
            collect_shape(
                &clipped.shape,
                clipped.clip_rect,
                clipped.transform_after_tessellation,
                &mut backgrounds,
            );
        }
    }

    backgrounds
        .iter()
        .enumerate()
        .filter_map(|(index, background)| {
            background.alignment_issue(&backgrounds[..index], output.pixels_per_point)
        })
        .collect()
}

/// Assign each shape to the most recently painted enclosing background.
///
/// A shape can be clipped more tightly than its background, like the text inside a text
/// edit, but not more loosely.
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
        Shape::Rect(rect)
            if 0.0 < rect.blur_width
                || (rect.fill == Color32::TRANSPARENT && rect.stroke.is_empty()) =>
        {
            return;
        }
        Shape::Rect(rect) if rect.brush.is_none() && rect.angle == 0.0 => (rect.rect, true),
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

    if let Some(background) = backgrounds.iter_mut().rev().find(|background| {
        background.bounds != bounds
            && background.bounds.contains_rect(bounds)
            && background.clip_rect.contains_rect(clip_rect)
    }) {
        background.contents.push(PaintedShape {
            shape,
            bounds,
            is_background,
        });
    }

    if is_background {
        backgrounds.push(Background {
            bounds,
            clip_rect,
            contents: Vec::new(),
        });
    }
}

impl Background<'_> {
    /// Describe a nearby row whose items differ from the background's center.
    fn alignment_issue(
        &self,
        earlier_backgrounds: &[Self],
        pixels_per_point: f32,
    ) -> Option<AlignmentIssue> {
        if let [item] = self.contents.as_slice()
            && (item.is_background
                || MAX_LONE_ITEM_X_OFFSET_POINTS
                    < (item.bounds.center().x - self.bounds.center().x).abs())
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
        let mut contents: Vec<_> = self.contents.iter().collect();
        contents.sort_by_key(|item| OrderedFloat(item.bounds.left()));
        if contents
            .windows(2)
            .any(|pair| pair[1].bounds.left() < pair[0].bounds.right())
        {
            return None;
        }

        if earlier_backgrounds.iter().rev().any(|background| {
            let center_y = background.bounds.center().y;
            contents.iter().all(|item| {
                background.bounds.contains_rect(item.bounds)
                    && ((item.bounds.center().y - center_y) * pixels_per_point).abs()
                        <= TOLERANCE_PX
            })
        }) {
            return None;
        }

        let items = contents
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

        Some(AlignmentIssue {
            bounds: self.bounds,
            items,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How the last item in [`paint_row`] is clipped, relative to its background.
    #[derive(Clone, Copy)]
    enum Clip {
        Same,
        Tighter,
        Looser,
    }

    fn paint_row(ui: &egui::Ui, offset: f32, clip: Clip) {
        use egui::{Align2, FontId, pos2, vec2};

        let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(160.0, 24.0));
        let painter = ui.painter();
        let (background_clip, item_clip) = match clip {
            Clip::Same => (painter.clip_rect(), painter.clip_rect()),
            Clip::Tighter => (painter.clip_rect(), rect),
            Clip::Looser => (rect.expand(1.0), painter.clip_rect()),
        };
        painter
            .with_clip_rect(background_clip)
            .add(Shape::Vec(vec![Shape::rect_filled(
                rect,
                4,
                Color32::BLACK,
            )]));
        painter.with_clip_rect(background_clip).text(
            rect.left_center() + vec2(8.0, 0.0),
            Align2::LEFT_CENTER,
            "A centered label",
            FontId::default(),
            Color32::WHITE,
        );
        painter.with_clip_rect(item_clip).circle_filled(
            rect.right_center() + vec2(-8.0, offset),
            3.0,
            Color32::WHITE,
        );
    }

    #[test]
    fn another_background_can_center_the_same_row() {
        use egui::{Align2, FontId, pos2, vec2};

        for (earlier_width, expected) in [(160.0, 0), (100.0, 1)] {
            let harness = Harness::new_ui(move |ui| {
                let painter = ui.painter();
                painter.rect_filled(
                    Rect::from_min_size(pos2(10.0, 10.0), vec2(earlier_width, 24.0)),
                    4,
                    Color32::BLUE,
                );
                painter.rect_filled(
                    Rect::from_min_size(pos2(20.0, 10.0), vec2(140.0, 28.0)),
                    4,
                    Color32::BLACK,
                );
                painter.text(
                    pos2(28.0, 22.0),
                    Align2::LEFT_CENTER,
                    "A centered label",
                    FontId::default(),
                    Color32::WHITE,
                );
                painter.circle_filled(pos2(150.0, 22.0), 3.0, Color32::WHITE);
            });
            let issues = alignment_issues(harness.output());
            assert_eq!(issues.len(), expected, "{issues:?}");
        }
    }

    #[test]
    fn a_shifted_text_line_is_reported_beside_a_centered_icon() {
        use egui::{Align2, FontId, pos2, vec2};

        for (text_shift, expected) in [(0.0, 0), (-3.0, 1)] {
            let harness = Harness::new_ui(move |ui| {
                let painter = ui.painter();
                let bounds = Rect::from_min_size(pos2(10.0, 10.0), vec2(532.0, 42.0));
                painter.rect_filled(bounds, 9, Color32::BLACK);
                painter.text(
                    bounds.left_center() + vec2(14.0, text_shift),
                    Align2::LEFT_CENTER,
                    "file:///path/to/asset.rrd",
                    FontId::monospace(12.0),
                    Color32::WHITE,
                );
                painter.circle_filled(bounds.right_center() - vec2(24.0, 0.0), 7.0, Color32::WHITE);
            });
            let issues = alignment_issues(harness.output());
            assert_eq!(issues.len(), expected, "{issues:?}");
            if let Some(issue) = issues.first() {
                assert!(issue.to_string().contains("-3.00 px: text"), "{issue}");
            }
        }
    }

    #[test]
    fn a_nested_background_alone_is_not_row_content() {
        use egui::{pos2, vec2};

        let harness = Harness::new_ui(|ui| {
            let painter = ui.painter();
            painter.rect_filled(
                Rect::from_min_size(pos2(10.0, 10.0), vec2(80.0, 28.0)),
                4,
                Color32::BLUE,
            );
            painter.rect_filled(
                Rect::from_min_size(pos2(20.0, 10.0), vec2(60.0, 20.0)),
                4,
                Color32::BLACK,
            );
        });
        let issues = alignment_issues(harness.output());
        assert!(issues.is_empty(), "{issues:?}");
    }

    #[test]
    fn reports_near_misses_clipped_inside_the_background() {
        for (pixels_per_point, offset, clip, expected) in [
            (1.0, 0.0, Clip::Same, false),
            (1.0, 0.5, Clip::Same, false),
            (2.0, 0.5, Clip::Same, true),
            (1.0, 1.0, Clip::Same, true),
            (1.0, 5.5, Clip::Same, true),
            (1.0, 7.0, Clip::Same, false),
            (1.0, 1.0, Clip::Tighter, true),
            (1.0, 1.0, Clip::Looser, false),
        ] {
            let harness = Harness::builder()
                .with_pixels_per_point(pixels_per_point)
                .build_ui(move |ui| paint_row(ui, offset, clip));
            let issues = alignment_issues(harness.output());
            assert_eq!(issues.len(), usize::from(expected), "{issues:?}");
            if let Some(issue) = issues.first() {
                let issue = issue.to_string();
                assert!(issue.contains("A centered label"), "{issue}");
                let offset_px = offset * pixels_per_point;
                assert!(issue.contains(&format!("{offset_px:+.2} px")), "{issue}");
            }
        }
    }

    #[test]
    fn a_background_needs_a_visible_fill_or_outline() {
        use egui::{Stroke, StrokeKind, pos2, vec2};

        for (fill, stroke, expected) in [
            (Color32::BLACK, Stroke::NONE, 1),
            (Color32::TRANSPARENT, Stroke::new(1.0, Color32::WHITE), 1),
            (Color32::TRANSPARENT, Stroke::NONE, 0),
        ] {
            let harness = Harness::new_ui(move |ui| {
                let painter = ui.painter();
                let rect = Rect::from_min_size(pos2(20.0, 20.0), vec2(24.0, 24.0));
                painter.rect(rect, 4, fill, stroke, StrokeKind::Inside);
                painter.circle_filled(rect.center() + vec2(0.0, 2.0), 3.0, Color32::WHITE);
            });
            let issues = alignment_issues(harness.output());
            assert_eq!(issues.len(), expected, "{issues:?}");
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
                .build_ui(|ui| paint_row(ui, 2.0, Clip::Same))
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

    #[cfg(feature = "snapshot")]
    #[test]
    fn snapshot_alignment_saves_crops() -> Result<(), Box<dyn core::error::Error>> {
        use crate::{SnapshotOptions, TestRenderer};

        struct Renderer;

        impl TestRenderer for Renderer {
            fn handle_delta(&mut self, delta: &mut egui::TexturesDelta) {
                delta.clear();
            }

            fn render(
                &mut self,
                _: &egui::Context,
                _: &FullOutput,
            ) -> Result<image::RgbaImage, String> {
                Ok(image::RgbaImage::from_fn(400, 92, |x, y| {
                    image::Rgba([u8::try_from(x).unwrap_or_default(), y as u8, 0, 255])
                }))
            }
        }

        let directory = tempfile::tempdir()?;
        let default_path = directory.path().join("default");
        let custom_path = directory.path().join("custom");
        let custom_options = SnapshotOptions::new().output_path(&custom_path);
        let mut harness = Harness::builder()
            .with_options(SnapshotOptions::new().output_path(&default_path))
            .with_pixels_per_point(2.0)
            .with_size([200.0, 46.0])
            .renderer(Renderer)
            .build_ui(|ui| paint_row(ui, 2.0, Clip::Same));

        for (result, output_path) in [
            (harness.try_snapshot("nested/row"), default_path),
            (
                harness.try_snapshot_options("nested/row", &custom_options),
                custom_path,
            ),
        ] {
            let path = output_path.join("nested/row.alignment-1.new.png");
            let Err(err) = result else {
                panic!("Expected an alignment error");
            };
            assert!(
                err.to_string().contains(&path.display().to_string()),
                "{err}"
            );
            let crop = image::open(path)?.into_rgba8();
            assert_eq!(crop.dimensions(), (384, 84));
            assert_eq!(*crop.get_pixel(0, 0), image::Rgba([8, 8, 0, 255]));
        }
        Ok(())
    }
}
