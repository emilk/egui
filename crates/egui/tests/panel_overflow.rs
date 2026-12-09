//! Regression tests for panels whose contents are larger than the panel itself.
//!
//! `Panel` clamps the rect it reports to `outer_size_range.max`, but it used to
//! keep the edge _opposite_ the panel's fixed edge. For right and bottom panels
//! the overflowing contents had already pushed that edge outside the parent, so
//! the clamped rect ended up entirely outside the parent: the panel reserved no
//! space and was effectively gone. The clamp must keep the panel anchored to
//! its fixed edge instead.

use egui::{Context, Panel, Pos2, RawInput, Rect, Ui, Vec2, vec2};

const SCREEN_SIZE: Vec2 = vec2(400.0, 300.0);
const PANEL_SIZE: f32 = 100.0;

fn run_frame(ctx: &Context, time: f64, mut show: impl FnMut(&mut Ui)) {
    let input = RawInput {
        screen_rect: Some(Rect::from_min_size(Pos2::ZERO, SCREEN_SIZE)),
        time: Some(time),
        predicted_dt: 1.0 / 60.0,
        ..Default::default()
    };
    let mut output = ctx.run_ui(input, |ui| show(ui));
    output.textures_delta.clear();
}

fn side_name(side: usize) -> &'static str {
    ["left", "right", "top", "bottom"][side]
}

fn panel(side: usize) -> Panel {
    match side {
        0 => Panel::left("panel"),
        1 => Panel::right("panel"),
        2 => Panel::top("panel"),
        _ => Panel::bottom("panel"),
    }
}

/// Space reserved by a panel on `side`, measured from the side of the screen it
/// is attached to.
fn reserved(side: usize, available: Rect) -> f32 {
    match side {
        0 => available.min.x,
        1 => SCREEN_SIZE.x - available.max.x,
        2 => available.min.y,
        _ => SCREEN_SIZE.y - available.max.y,
    }
}

#[test]
fn overflowing_contents_stay_anchored_to_the_panel_side() {
    let screen = Rect::from_min_size(Pos2::ZERO, SCREEN_SIZE);

    for side in 0..4 {
        let ctx = Context::default();
        let mut panel_rect = Rect::NOTHING;
        let mut space_reserved = 0.0;

        // A few frames, since the panel size is stored between frames:
        for frame in 0..3 {
            run_frame(&ctx, f64::from(frame) / 60.0, |ui| {
                panel_rect = panel(side)
                    .exact_size(PANEL_SIZE)
                    .show(ui, |ui| {
                        // Much larger than the panel, along both axes:
                        ui.allocate_space(Vec2::splat(2.0 * PANEL_SIZE));
                    })
                    .response
                    .rect;
                space_reserved = reserved(side, ui.available_rect_before_wrap());
            });
        }

        let side = side_name(side);
        assert!(
            screen.expand(0.5).contains_rect(panel_rect),
            "{side} panel rect {panel_rect:?} escaped the {screen:?} screen"
        );
        assert!(
            (space_reserved - PANEL_SIZE).abs() < 0.5,
            "{side} panel reserved {space_reserved} points, expected {PANEL_SIZE}"
        );
    }
}

#[test]
fn collapsing_panel_keeps_its_slide() {
    let ctx = Context::default();
    ctx.all_styles_mut(|style| style.animation_time = 0.2);
    let mut is_expanded = true;
    let mut time = 0.0;

    let frame = |time: &mut f64, is_expanded: &mut bool| {
        *time += 1.0 / 60.0;
        let mut space_reserved = 0.0;
        run_frame(&ctx, *time, |ui| {
            Panel::right("panel")
                .resizable(true)
                .exact_size(PANEL_SIZE)
                .show_collapsible(ui, is_expanded, |ui| {
                    ui.allocate_space(Vec2::splat(2.0 * PANEL_SIZE));
                });
            space_reserved = reserved(1, ui.available_rect_before_wrap());
        });
        space_reserved
    };

    // Settle the expanded panel:
    for _ in 0..3 {
        frame(&mut time, &mut is_expanded);
    }

    is_expanded = false;
    let mut space_reserved = vec![];
    for _ in 0..15 {
        space_reserved.push(frame(&mut time, &mut is_expanded));
    }

    assert!(
        space_reserved.windows(2).all(|w| w[1] <= w[0] + 0.5),
        "the space reserved while collapsing should only shrink: {space_reserved:?}"
    );
    assert!(
        *space_reserved.last().unwrap() < 0.5,
        "the panel should be fully collapsed at the end: {space_reserved:?}"
    );
    // The slide starts at the panel size, not at zero:
    assert!(
        0.5 * PANEL_SIZE < space_reserved[0],
        "the first collapse frame reserved {} points, expected more than {}: {space_reserved:?}",
        space_reserved[0],
        0.5 * PANEL_SIZE
    );
}
