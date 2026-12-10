use emath::{Align, Align2, Rect, Vec2};

use crate::{AsIdSalt, Direction, IdSalt, InnerResponse, Ui, UiBuilder};

/// Align some widgets of unknown size within the available space of a [`Ui`].
///
/// For instance, this can put a group of widgets in the bottom-right corner of the parent [`Ui`].
///
/// egui is an immediate mode GUI, so the size of the contents is not known until they have been added.
/// This container remembers the size from the previous pass, and uses that to place the contents.
/// On the first pass (when no size is known yet) the contents are added invisibly,
/// and a new pass is requested with [`crate::Context::request_discard`], so there is no visible flicker.
///
/// Like a [`crate::Panel`], this reserves space in the parent [`Ui`] along its main axis,
/// so you can e.g. put something at the bottom of a vertical [`Ui`] and keep adding widgets above it:
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// egui::Aligned::new(egui::Align2::RIGHT_BOTTOM).show(ui, |ui| {
///     let _ = ui.button("Bottom right");
/// });
/// ui.label("This goes at the top, in the space left above the button");
/// # });
/// ```
///
/// More precisely: if the contents are aligned to the _end_ of the parent's main axis
/// (e.g. [`Align::Max`] in a top-down [`Ui`]), the cursor is moved so that widgets added afterwards
/// end up _before_ the contents. Otherwise the cursor advances past the contents, as usual.
///
/// ```
/// # egui::__run_test_ui(|ui| {
/// egui::Aligned::new(egui::Align2::RIGHT_BOTTOM).show(ui, |ui| {
///     ui.label("Bottom right");
///     let _ = ui.button("Click me");
/// });
/// # });
/// ```
#[must_use = "You should call .show()"]
#[derive(Clone, Copy, Debug)]
pub struct Aligned {
    align2: Align2,
    id_salt: Option<IdSalt>,
}

impl Aligned {
    /// Align the contents within the available space of the parent [`Ui`].
    pub fn new(align2: Align2) -> Self {
        Self {
            align2,
            id_salt: None,
        }
    }

    /// A source for the unique [`crate::Id`], e.g. `.id_salt("second_aligned")` or `.id_salt(loop_index)`.
    ///
    /// Needed if you have several [`Aligned`] in the same [`Ui`].
    #[inline]
    pub fn id_salt(mut self, id_salt: impl AsIdSalt) -> Self {
        self.id_salt = Some(IdSalt::new(id_salt));
        self
    }

    /// Show the contents.
    pub fn show<R>(self, ui: &mut Ui, add_contents: impl FnOnce(&mut Ui) -> R) -> InnerResponse<R> {
        let Self { align2, id_salt } = self;

        let id_salt = id_salt.unwrap_or_else(|| IdSalt::new("aligned"));
        let id = ui.make_persistent_id(id_salt);
        let size_id = id.with("size");

        let available_rect = ui.available_rect_before_wrap();
        let cursor_before = ui.cursor();
        let last_size: Option<Vec2> = ui.data(|d| d.get_temp(size_id));

        let content_rect = if let Some(size) = last_size {
            let left_top = place(align2, size, available_rect).left_top();

            // Keep the full available size, in case the contents grow this pass:
            Rect::from_min_size(left_top, available_rect.size())
        } else {
            available_rect
        };

        let mut builder = UiBuilder::new().scope_id(id).max_rect(content_rect);
        if last_size.is_none() {
            // We don't know the size yet, so we can't place the contents correctly.
            // Add them invisibly to measure them, and then try again.
            builder = builder.invisible();
        }

        let response = ui.scope_builder(builder, add_contents);

        let size = response.response.rect.size();
        if last_size != Some(size) {
            ui.ctx().request_discard("Aligned: size changed");
        }
        ui.data_mut(|d| d.insert_temp(size_id, size));

        // Reserve space in the parent like a `Panel` would:
        // if the contents sit at the end of the parent's main axis,
        // move the cursor so that further widgets are placed _before_ the contents.
        // (`scope_builder` has already advanced the cursor _past_ the contents, which is
        // the right thing when they are at the start of the main axis, or centered.)
        //
        // We use where the contents _will_ end up (given their now known size),
        // so that this is correct also on the invisible measuring pass.
        let placed_rect = place(align2, size, available_rect);
        let main_dir = ui.layout().main_dir();
        let axis = usize::from(main_dir.is_vertical()); // 0 = x, 1 = y
        let spacing = ui.spacing().item_spacing[axis];
        let mut cursor = cursor_before;
        match (main_dir, align2.0[axis]) {
            (Direction::LeftToRight | Direction::TopDown, Align::Max) => {
                // If the contents are larger than the available space, there is no room to
                // reserve in front of them, so the cursor stays at the start of the Ui.
                cursor.max[axis] = (placed_rect.min[axis] - spacing).max(cursor.min[axis]);
                ui.set_cursor(cursor);
            }
            (Direction::RightToLeft | Direction::BottomUp, Align::Min) => {
                // Same as above, mirrored: keep the cursor at the end of the Ui.
                cursor.min[axis] = (placed_rect.max[axis] + spacing).min(cursor.max[axis]);
                ui.set_cursor(cursor);
            }
            _ => {}
        }

        response
    }
}

/// Where to put contents of the given size, aligned within `available_rect`.
///
/// Never places the contents above or to the left of the available space,
/// even if the contents are larger than the available space.
fn place(align2: Align2, size: Vec2, available_rect: Rect) -> Rect {
    let left_top = align2
        .align_size_within_rect(size, available_rect)
        .left_top()
        .max(available_rect.left_top());
    Rect::from_min_size(left_top, size)
}

#[cfg(test)]
mod tests {
    use emath::vec2;

    use crate::{Align2, Aligned, Context, FontDefinitions, Rect, Vec2};

    /// Run one frame of a single [`Aligned`] and return the rect of its contents, and the rect of the parent.
    fn run_frame(ctx: &Context) -> (Rect, Rect) {
        let mut rects = None;
        let output = ctx.run_ui(Default::default(), |ui| {
            let available_rect = ui.available_rect_before_wrap();
            let response = Aligned::new(Align2::RIGHT_BOTTOM).show(ui, |ui| {
                ui.allocate_space(vec2(30.0, 20.0));
            });
            rects = Some((response.response.rect, available_rect));
        });
        output.drop_without_applying_deltas();
        rects.expect("The closure was not called")
    }

    /// Run one frame of a single [`Aligned`] with contents of `content_size`,
    /// in a parent [`Ui`] of `parent_size` with the given layout and alignment,
    /// returning the rect of the contents and the rect of the widget added after them.
    fn run_frame_with(
        ctx: &Context,
        parent_size: Vec2,
        layout: crate::Layout,
        align2: Align2,
        content_size: Vec2,
    ) -> (Rect, Rect) {
        let mut rects = None;
        let input = crate::RawInput {
            screen_rect: Some(Rect::from_min_size(crate::Pos2::ZERO, parent_size)),
            ..Default::default()
        };
        let output = ctx.run_ui(input, |ui| {
            ui.with_layout(layout, |ui| {
                let response = Aligned::new(align2).show(ui, |ui| {
                    ui.allocate_space(content_size);
                });
                let next_rect = ui.allocate_space(vec2(10.0, 10.0)).1;
                rects = Some((response.response.rect, next_rect));
            });
        });
        output.drop_without_applying_deltas();
        rects.expect("The closure was not called")
    }

    /// Contents larger than the space they are aligned in must not push the cursor out of the
    /// parent [`Ui`] - there is simply no room to reserve in front of them.
    #[test]
    fn oversized_contents_keep_the_cursor_inside() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());

        let parent_size = vec2(100.0, 100.0);
        let content_size = vec2(200.0, 200.0);
        let layout = crate::Layout::top_down(crate::Align::Min);

        // First frame measures, second frame places:
        let _ = run_frame_with(
            &ctx,
            parent_size,
            layout,
            Align2::RIGHT_BOTTOM,
            content_size,
        );
        let (content_rect, next_rect) = run_frame_with(
            &ctx,
            parent_size,
            layout,
            Align2::RIGHT_BOTTOM,
            content_size,
        );

        assert_eq!(content_rect.size(), content_size);
        assert!(
            next_rect.min.y >= 0.0,
            "The cursor was pushed above the parent Ui: the next widget ended up at {next_rect:?}"
        );
    }

    /// The mirror case: right-to-left layout, contents aligned to the left.
    #[test]
    fn oversized_contents_keep_the_cursor_inside_rtl() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());

        let parent_size = vec2(100.0, 100.0);
        let content_size = vec2(200.0, 200.0);
        let layout = crate::Layout::right_to_left(crate::Align::Center);

        // First frame measures, second frame places:
        let _ = run_frame_with(&ctx, parent_size, layout, Align2::LEFT_TOP, content_size);
        let (content_rect, next_rect) =
            run_frame_with(&ctx, parent_size, layout, Align2::LEFT_TOP, content_size);

        assert_eq!(content_rect.size(), content_size);
        assert!(
            next_rect.max.x <= parent_size.x,
            "The cursor was pushed right of the parent Ui: the next widget ended up at {next_rect:?}"
        );
    }

    #[test]
    fn contents_end_up_aligned() {
        let ctx = Context::default();
        ctx.set_fonts(FontDefinitions::empty());

        // First frame measures, second frame places:
        run_frame(&ctx);
        let (content_rect, available_rect) = run_frame(&ctx);

        assert_eq!(content_rect.size(), vec2(30.0, 20.0));
        assert!((content_rect.right() - available_rect.right()).abs() < 0.01);
        assert!((content_rect.bottom() - available_rect.bottom()).abs() < 0.01);
    }
}
