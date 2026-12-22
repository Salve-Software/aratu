//! Pixel tests every backend passes: they draw small scenes and check pixels and bytes.

use std::time::{Duration, Instant};

use aratu_scene::{
    Atlas, Corners, GlyphId, GlyphStyle, Image, ImageId, ImageStyle, LayerId, PAGE_SLOTS,
    PictureId, Placement, QuadId, QuadStyle, Rect, Rgba, Room, Scene, Store, Track, Transform,
};

use crate::{Looks, QUADS_A_DRAW, SyncStats, Viewport};

const WHITE: Rgba = Rgba::WHITE;
const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);
const GREEN: Rgba = Rgba::rgb(0, 255, 0);

const RECT_BYTES: u64 = 16;
const STYLE_BYTES: u64 = 16;
const GLYPH_BYTES: u64 = 16;
/// How much the system's compositor may vary in a round corner, by what else it draws with it.
const COMPOSITOR_SLACK: u8 = 24;
/// How much a gradient, a blur or a corner cut in pieces may vary, by how a GPU rounds positions.
const SMOOTH_SLACK: u8 = 6;

/// A frame read back from the GPU, in RGBA, top to bottom.
pub struct Shot {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub draw_calls: u32,
}

impl Shot {
    pub fn at(&self, x: u32, y: u32) -> Rgba {
        let start = ((y * self.width + x) * 4) as usize;
        Rgba([
            self.pixels[start],
            self.pixels[start + 1],
            self.pixels[start + 2],
            self.pixels[start + 3],
        ])
    }
}

/// A backend drawing offscreen; `open` returns `None` on a machine without a GPU.
pub trait Stage: Sized {
    /// Whether uploads and draw calls can be counted; a backend with neither is checked by pixels.
    const COUNTS_UPLOADS: bool = true;

    fn open(width: u32, height: u32, scale: f32) -> Option<Self>;

    /// Draws a frame too, for a message is taken by one alone; the next is drawn with nothing new.
    fn sync(&mut self, scene: &mut Scene) -> SyncStats;

    fn shoot(&mut self, clear: Rgba) -> Shot;

    /// Has the box of a guest be a hole or not, in a backend that leaves holes.
    fn open_guest(&mut self, guest: u32, open: bool) {
        let _ = (guest, open);
        unimplemented!("a backend that leaves holes does this");
    }
}

fn expect_upload<S: Stage>(actual: SyncStats, expected: SyncStats, what: &str) {
    if S::COUNTS_UPLOADS {
        assert_eq!(actual, expected, "{what}");
    }
}

fn expect_bytes<S: Stage>(actual: SyncStats, expected: u64, what: &str) {
    if S::COUNTS_UPLOADS {
        assert_eq!(actual.bytes, expected, "{what}");
    }
}

fn expect_draw_calls<S: Stage>(shot: &Shot, most: u32) {
    if S::COUNTS_UPLOADS {
        let calls = shot.draw_calls;
        assert!((1..=most).contains(&calls), "{calls} draws, not {most}");
    }
}

/// Declares one `#[test]` per conformance case, for the given backend.
#[macro_export]
macro_rules! conformance_tests {
    ($stage:ty) => {
        $crate::conformance_tests!(@cases $stage;
            a_quad_has_a_fill_a_border_and_round_corners
            only_the_corners_asked_for_are_round
            a_radius_past_half_the_box_makes_a_pill
            a_gradient_goes_from_one_color_to_the_other
            a_gradient_follows_its_angle_and_its_box
            a_shadow_fades_over_its_blur
            a_shadow_has_the_corners_of_its_box
            a_slot_shows_whatever_comes_after_a_shadow_or_a_gradient
            boxes_of_every_kind_paint_in_the_order_of_their_slots
            what_a_box_over_everything_hides_shows_once_it_leaves
            boxes_that_hide_others_look_as_if_each_was_drawn_whole
            moving_one_quad_uploads_one_page
            moving_a_layer_uploads_no_slot
            a_removed_quad_leaves_nothing_behind
            later_slots_and_later_layers_paint_on_top
            logical_pixels_scale_with_the_display
            a_translucent_fill_blends_with_what_is_below
            a_layer_that_outgrows_its_buffers_is_rebuilt
            a_translucent_border_shows_the_fill_beneath_it
            a_clipped_layer_paints_only_inside_its_clip
            the_clip_stays_put_when_its_layer_moves
            layers_paint_in_the_scene_order_and_leave_when_removed
            a_layer_fades_everything_in_it
            a_layer_faded_out_costs_no_draw_call
            a_scaled_layer_grows_around_its_pivot
            a_turned_layer_turns_its_quads
            a_transform_uploads_no_slot
            a_layer_on_a_track_is_drawn_on_its_way
            a_clip_goes_along_the_track_of_its_layer
            a_track_that_ended_leaves_its_layer_at_the_last_place
            a_layer_placed_again_leaves_its_track
            a_stretched_layer_looks_as_one_with_larger_boxes
            a_box_stretches_along_the_track_of_its_layer
        );
    };
    (glyphs $stage:ty) => {
        $crate::conformance_tests!(@cases $stage;
            a_glyph_is_painted_through_the_atlas
            a_moved_glyph_keeps_its_extent_until_hidden
            glyph_coverage_scales_the_color
            glyphs_paint_above_the_quads_of_their_layer
            the_atlas_uploads_only_what_changed
            glyphs_survive_the_atlas_filling_up
            glyphs_keep_their_pixels_when_the_atlas_grows
            glyphs_keep_their_pixels_when_the_atlas_is_packed
            a_glyph_can_go_where_one_left_before_the_atlas_was_packed
            a_glyph_with_no_room_on_screen_comes_back_as_it_was
            a_glyph_blends_with_nothing_past_the_atlas_in_use
            a_removed_layer_takes_its_glyphs_along
            text_that_comes_and_goes_never_mixes
        );
    };
    (images $stage:ty) => {
        $crate::conformance_tests!(@cases $stage;
            a_picture_shows_its_image_across_its_rect
            a_picture_shows_only_its_source
            a_rounded_picture_leaves_its_corners_clear
            only_the_corners_asked_for_of_a_picture_are_round
            pictures_paint_above_quads_and_under_glyphs
            a_translucent_image_blends_with_what_is_below
            an_image_is_uploaded_once_and_a_move_is_one_rect
            a_picture_of_a_removed_image_draws_nothing
            a_layer_fades_and_clips_its_pictures
            a_removed_layer_takes_its_pictures_along
            random_changes_look_as_if_drawn_anew
        );
    };
    (looks $stage:ty) => {
        $crate::conformance_tests!(@cases $stage;
            what_is_hidden_or_out_of_sight_costs_no_draw_call
        );
    };
    (guests $stage:ty) => {
        $crate::conformance_tests!(@cases $stage;
            a_guest_that_is_open_leaves_a_hole_as_round_as_its_box
            what_is_over_a_guest_is_over_its_hole
            a_hole_fades_moves_and_is_cut_with_its_layer
        );
    };
    (@cases $stage:ty; $($case:ident)*) => {
        $(
            #[test]
            fn $case() {
                $crate::conformance::$case::<$stage>();
            }
        )*
    };
}

pub fn a_quad_has_a_fill_a_border_and_round_corners<S: Stage>() {
    let Some(mut stage) = S::open(64, 80, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].quads.insert(
        Rect::new(10.0, 10.0, 40.0, 40.0),
        QuadStyle::fill(RED).radius(10.0).border(2.0, BLUE),
    );

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    expect_draw_calls::<S>(&shot, 1);
    assert_eq!(shot.at(30, 30), RED, "center");
    assert_eq!(shot.at(30, 13), RED, "just inside the border");
    assert_eq!(shot.at(30, 10), BLUE, "top edge");
    assert_eq!(shot.at(49, 30), BLUE, "right edge");
    assert_eq!(shot.at(2, 2), WHITE, "outside");
    assert_eq!(
        shot.at(11, 11),
        WHITE,
        "inside the bounds, outside the corner"
    );
    assert_eq!(shot.at(30, 60), WHITE, "below");
}

/// Boxes large enough for a shader of their own, each one covering part of the one before it.
pub fn boxes_of_every_kind_paint_in_the_order_of_their_slots<S: Stage>() {
    let Some(mut stage) = S::open(400, 400, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let colors = [RED, GREEN, BLUE];
    let kinds: [fn(Rgba) -> QuadStyle; 4] = [
        QuadStyle::fill,
        |color| QuadStyle::shadow(color, 1.0),
        |color| QuadStyle::fill(color).border(2.0, color),
        |color| QuadStyle::gradient(color, color, 0.0).radius(4.0),
    ];
    let mut ids = Vec::new();
    for step in 0..12 {
        let rect = Rect::new(step as f32 * 10.0, step as f32 * 10.0, 280.0, 280.0);
        let style = kinds[step * 7 % 4](colors[step % 3]);
        ids.push(scene[layer].quads.insert(rect, style));
    }
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    for step in 0..12_u32 {
        let (near, color) = (step * 10 + 5, colors[step as usize % 3]);
        expect_near(&shot, (near, near), color, &format!("step {step}"));
        expect_near(&shot, (near, 270), color, &format!("step {step}"));
    }

    for (step, id) in ids.iter().enumerate() {
        let style = kinds[step % 4](colors[(step + 1) % 3]);
        scene[layer].quads.set_style(*id, style);
    }
    scene[layer].quads.remove(ids[6]);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    for step in (0..12_u32).filter(|step| *step != 6) {
        let (near, color) = (step * 10 + 5, colors[(step as usize + 1) % 3]);
        expect_near(&shot, (near, near), color, &format!("changed step {step}"));
    }
    expect_near(&shot, (65, 65), colors[0], "step 5, once 6 is gone");
}

/// Whether some box of a store would be drawn without the part another hides.
fn leaves_something_out(boxes: &Store<QuadStyle>, viewport: Viewport) -> bool {
    let (mut looks, mut found) = (Looks::default(), false);
    looks.sync(boxes, viewport);
    let all = Rect::new(-1e6, -1e6, 2e6, 2e6);
    looks.runs(0, all, &Placement::default(), |_, ahead, _| {
        found |= ahead > 0
    });
    found
}

/// Large boxes of every kind at any place, in one layer and with a layer for each.
pub fn boxes_that_hide_others_look_as_if_each_was_drawn_whole<S: Stage>() {
    let viewport = Viewport {
        width: 380,
        height: 280,
        scale: 2.0,
    };
    let open = || S::open(viewport.width, viewport.height, viewport.scale);
    let (Some(mut one), Some(mut other)) = (open(), open()) else {
        return;
    };
    let slack = match S::COUNTS_UPLOADS {
        true => SMOOTH_SLACK,
        false => COMPOSITOR_SLACK,
    };
    let (mut together, mut apart) = (Scene::new(), Scene::new());
    let mut left_out = 0;
    for seed in 1..=12 {
        let mut random = Random(seed);
        let layer = together.push_layer();
        let mut layers = Vec::new();
        let mut rect = Rect::new(4.3, 3.7, 181.0, 133.0);
        for step in 0..10 {
            let [x, y] = [0; 2].map(|_| random.below(160) as f32 / 16.0);
            rect = match seed % 3 {
                0 => Rect::new(rect.x + x, rect.y + y, rect.w - 1.7 * x, rect.h - 1.4 * y),
                1 if step % 2 == 1 => rect,
                _ => Rect::new(4.0 * x, 3.0 * y, 90.3 + 6.0 * y, 71.8 + 5.0 * x),
            };
            let (color, end) = (random.color(), random.color());
            let blur = 1.0 + random.below(20) as f32;
            let style = match random.below(if step % 2 == 1 { 4 } else { 6 }) {
                0 | 1 => QuadStyle::fill(color),
                2 => QuadStyle::fill(color).border(1.5, end),
                3 => QuadStyle::gradient(color, end, 0.7),
                _ => QuadStyle::shadow(color, blur),
            };
            let style = style.radius(random.pick(&[0.0, 0.0, 6.0, 18.5, 60.0]));
            together[layer].quads.insert(rect, style);
            let alone = apart.push_layer();
            apart[alone].quads.insert(rect, style);
            layers.push(alone);
        }
        left_out += u32::from(leaves_something_out(&together[layer].quads, viewport));
        one.sync(&mut together);
        other.sync(&mut apart);
        let shots = [one.shoot(WHITE), other.shoot(WHITE)];
        let rows = 0..viewport.height;
        for (x, y) in rows.flat_map(|y| (0..viewport.width).map(move |x| (x, y))) {
            let [Rgba(here), Rgba(there)] = [0, 1].map(|at| shots[at].at(x, y));
            let mut channels = here.iter().zip(there);
            assert!(
                channels.all(|(a, b)| a.abs_diff(b) <= slack),
                "seed {seed}, ({x}, {y}): {here:?} together and {there:?} apart",
            );
        }
        together.remove_layer(layer);
        layers.into_iter().for_each(|id| apart.remove_layer(id));
    }
    assert!(left_out > 8, "only {left_out} of them leave something out");
}

pub fn what_a_box_over_everything_hides_shows_once_it_leaves<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let [below, above] = [scene.push_layer(), scene.push_layer()];
    let whole = Rect::new(0.0, 0.0, 64.0, 64.0);
    let small = |x: f32| Rect::new(x, 10.0, 20.0, 20.0);
    scene[below].quads.insert(small(0.0), QuadStyle::fill(RED));
    scene[above].quads.insert(small(30.0), QuadStyle::fill(RED));
    let cover = scene[above].quads.insert(whole, QuadStyle::fill(BLUE));
    scene[above]
        .quads
        .insert(small(40.0), QuadStyle::fill(GREEN));
    let mut shoot = |scene: &mut Scene| {
        stage.sync(scene);
        let shot = stage.shoot(WHITE);
        [(5, 15), (35, 15), (45, 15), (5, 50)].map(|(x, y)| shot.at(x, y))
    };
    assert_eq!(
        shoot(&mut scene),
        [BLUE, BLUE, GREEN, BLUE],
        "over everything"
    );

    scene[above].set_offset([32.0, 0.0]);
    assert_eq!(shoot(&mut scene), [RED, BLUE, BLUE, WHITE], "to one side");

    scene[above].set_offset([0.0, 0.0]);
    scene[above].set_opacity(0.0);
    assert_eq!(shoot(&mut scene), [RED, WHITE, WHITE, WHITE], "faded out");

    scene[above].set_opacity(1.0);
    scene[above].quads.remove(cover);
    assert_eq!(shoot(&mut scene), [RED, RED, GREEN, WHITE], "removed");
}

pub fn what_is_hidden_or_out_of_sight_costs_no_draw_call<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let [below, above] = [scene.push_layer(), scene.push_layer()];
    let small = Rect::new(0.0, 0.0, 20.0, 20.0);
    let whole = Rect::new(0.0, 0.0, 64.0, 64.0);
    let mut calls = |scene: &mut Scene| {
        stage.sync(scene);
        stage.shoot(WHITE).draw_calls
    };
    for _ in 0..PAGE_SLOTS {
        scene[below].quads.insert(small, QuadStyle::fill(RED));
    }
    let far = scene[below].quads.insert(small, QuadStyle::fill(RED));
    scene[above].quads.insert(small, QuadStyle::fill(RED));
    assert_eq!(calls(&mut scene), 2, "one for each layer");

    let cover = scene[above].quads.insert(whole, QuadStyle::fill(BLUE));
    assert_eq!(calls(&mut scene), 0, "all hidden by the color of the frame");
    scene[above].quads.insert(small, QuadStyle::fill(GREEN));
    assert_eq!(calls(&mut scene), 1, "what is above it");
    scene[above].quads.remove(cover);

    scene[below].set_offset([0.0, 100.0]);
    assert_eq!(calls(&mut scene), 1, "the layer below is out of sight");
    let near = Rect::new(0.0, -100.0, 20.0, 20.0);
    scene[below].quads.set_rect(far, near);
    assert_eq!(calls(&mut scene), 2, "but for its second page");
}

fn expect_near(shot: &Shot, (x, y): (u32, u32), expected: Rgba, what: &str) {
    let shown = shot.at(x, y);
    let off = (shown.0.iter().zip(expected.0)).map(|(a, b)| a.abs_diff(b));
    let off = off.max().unwrap_or(0);
    assert!(
        off <= SMOOTH_SLACK,
        "{what}, ({x}, {y}): {shown:?} for {expected:?}"
    );
}

/// The color `part` of the way from one to another.
fn between(from: Rgba, to: Rgba, part: f32) -> Rgba {
    let mut mixed = [0; 4];
    for (at, mixed) in mixed.iter_mut().enumerate() {
        let (from, to) = (f32::from(from.0[at]), f32::from(to.0[at]));
        *mixed = (from + (to - from) * part).round() as u8;
    }
    Rgba(mixed)
}

pub fn only_the_corners_asked_for_are_round<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let style = QuadStyle::fill(RED).radius(16.0);
    let style = style.corners(Corners::TOP_LEFT | Corners::BOTTOM_RIGHT);
    let rect = Rect::new(10.0, 10.0, 40.0, 40.0);
    let id = scene[layer].quads.insert(rect, style);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(11, 11), WHITE, "top left");
    assert_eq!(shot.at(48, 48), WHITE, "bottom right");
    assert_eq!(shot.at(49, 10), RED, "top right");
    assert_eq!(shot.at(10, 49), RED, "bottom left");
    assert_eq!(shot.at(30, 30), RED, "the middle");

    let style = QuadStyle::fill(RED).radius(16.0).border(2.0, BLUE);
    scene[layer].quads.set_style(id, style);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    for corner in [(11, 11), (48, 48), (48, 11), (11, 48)] {
        assert_eq!(shot.at(corner.0, corner.1), WHITE, "all four, {corner:?}");
    }
    assert_eq!(shot.at(30, 10), BLUE, "with a border");
}

pub fn a_radius_past_half_the_box_makes_a_pill<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let pill = QuadStyle::fill(RED).radius(999.0);
    let rect = Rect::new(4.0, 4.0, 40.0, 20.0);
    let id = scene[layer].quads.insert(rect, pill);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(5, 5), WHITE, "round to half its height");
    assert_eq!(shot.at(16, 5), RED, "and straight past it");
    assert_eq!(shot.at(5, 14), RED, "to its very end");

    let taller = Rect::new(4.0, 4.0, 40.0, 40.0);
    scene[layer].quads.set_rect(id, taller);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(8, 8), WHITE, "a circle once it is as tall");
    assert_eq!(shot.at(24, 5), RED);
    assert_eq!(shot.at(24, 42), RED);
}

pub fn a_gradient_goes_from_one_color_to_the_other<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let down = QuadStyle::gradient(RED, BLUE, std::f32::consts::PI);
    let id = scene[layer]
        .quads
        .insert(Rect::new(8.0, 8.0, 48.0, 48.0), down);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    expect_draw_calls::<S>(&shot, 1);
    for (y, x) in [(8, 9), (20, 30), (32, 54), (55, 20)] {
        let part = (y as f32 + 0.5 - 8.0) / 48.0;
        expect_near(&shot, (x, y), between(RED, BLUE, part), "down");
    }
    assert_eq!(shot.at(4, 30), WHITE, "outside");

    let shorter = Rect::new(8.0, 8.0, 48.0, 16.0);
    scene[layer].quads.set_rect(id, shorter);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    expect_near(&shot, (30, 16), between(RED, BLUE, 8.5 / 16.0), "shorter");
    assert_eq!(shot.at(30, 30), WHITE, "where it was");

    let round = QuadStyle::gradient(GREEN, BLUE, 0.0).radius(8.0);
    scene[layer].quads.set_style(id, round);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    expect_near(&shot, (30, 23), between(GREEN, BLUE, 0.5 / 16.0), "up");
    expect_near(&shot, (30, 8), between(GREEN, BLUE, 15.5 / 16.0), "up");
    assert_eq!(shot.at(8, 8), WHITE, "with round corners");
}

pub fn a_gradient_follows_its_angle_and_its_box<S: Stage>() {
    let Some(mut stage) = S::open(100, 60, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let radians = 135.0_f32.to_radians();
    scene[layer].quads.insert(
        Rect::new(10.0, 10.0, 80.0, 40.0),
        QuadStyle::gradient(RED, BLUE, radians),
    );
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    let along = |x: u32, y: u32| (x as f32 + 0.5 - 10.0 + y as f32 + 0.5 - 10.0) / 120.0;
    for (x, y) in [(10, 10), (89, 49), (89, 10), (10, 49), (50, 30), (30, 45)] {
        let expected = between(RED, BLUE, along(x, y));
        expect_near(&shot, (x, y), expected, "as far along at 45 degrees");
    }
}

pub fn a_shadow_fades_over_its_blur<S: Stage>() {
    let Some(mut stage) = S::open(100, 100, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let shadow = QuadStyle::shadow(BLUE, 10.0);
    let rect = Rect::new(25.5, 25.5, 50.0, 50.0);
    let id = scene[layer].quads.insert(rect, shadow);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    expect_draw_calls::<S>(&shot, 1);
    let shade = |coverage| between(WHITE, BLUE, coverage);
    expect_near(&shot, (50, 50), BLUE, "the middle");
    for (off, coverage) in [(0, 0.5), (5, 0.1587), (10, 0.0228), (18, 0.0)] {
        expect_near(&shot, (25 - off, 50), shade(coverage), "to the left");
        expect_near(&shot, (75 + off, 50), shade(coverage), "to the right");
        expect_near(&shot, (50, 25 - off), shade(coverage), "above");
        expect_near(&shot, (50, 75 + off), shade(coverage), "below");
    }
    expect_near(&shot, (30, 50), shade(0.8413), "inside");
    expect_near(&shot, (25, 25), shade(0.25), "a corner");

    let smaller = Rect::new(25.5, 25.5, 20.0, 50.0);
    scene[layer].quads.set_rect(id, smaller);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    expect_near(&shot, (45, 50), shade(0.5), "its new edge");
    expect_near(&shot, (70, 50), WHITE, "where it was");
}

pub fn a_shadow_has_the_corners_of_its_box<S: Stage>() {
    let Some(mut stage) = S::open(100, 100, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let shadow = QuadStyle::shadow(Rgba::BLACK, 4.0).radius(25.0);
    let shadow = shadow.corners(Corners::TOP | Corners::BOTTOM_LEFT);
    scene[layer]
        .quads
        .insert(Rect::new(25.0, 25.0, 50.0, 50.0), shadow);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    for (x, y) in [(27, 27), (72, 27), (27, 72)] {
        assert_eq!(shot.at(x, y), WHITE, "past a round corner, ({x}, {y})");
    }
    let Rgba([level, ..]) = shot.at(72, 72);
    assert!(level < 60, "inside the square one: {level}");
    expect_near(&shot, (50, 50), Rgba::BLACK, "the middle");
}

pub fn a_slot_shows_whatever_comes_after_a_shadow_or_a_gradient<S: Stage>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let rect = Rect::new(16.0, 16.0, 16.0, 16.0);
    let shadow = QuadStyle::shadow(BLUE, 8.0).radius(8.0);
    let gradient = QuadStyle::gradient(RED, BLUE, 0.0).corners(Corners::TOP);
    let plain = QuadStyle::fill(GREEN);
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let mut id = scene[layer].quads.insert(rect, plain);
    for style in [shadow, plain, gradient, plain, gradient, shadow, gradient] {
        scene[layer].quads.remove(id);
        id = scene[layer].quads.insert(rect, style);
        stage.sync(&mut scene);
        let shot = stage.shoot(WHITE);
        let mut only = Scene::new();
        let layer = only.push_layer();
        only[layer].quads.insert(rect, style);
        let Some(mut fresh) = S::open(48, 48, 1.0) else {
            return;
        };
        fresh.sync(&mut only);
        let alone = fresh.shoot(WHITE);
        for (x, y) in [(24, 24), (16, 24), (12, 24), (24, 13), (17, 17), (40, 24)] {
            expect_near(&shot, (x, y), alone.at(x, y), "as in a new slot");
        }
    }
    scene[layer].quads.remove(id);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(12, 24), WHITE, "nothing left behind");
}

pub fn moving_one_quad_uploads_one_page<S: Stage>() {
    let Some(mut stage) = S::open(400, 400, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let ids: Vec<_> = (0..10_000)
        .map(|index| {
            let (column, row) = (index % 100, index / 100);
            let rect = Rect::new(column as f32 * 4.0, row as f32 * 4.0, 2.0, 2.0);
            scene[layer].quads.insert(rect, QuadStyle::fill(RED))
        })
        .collect();

    let first = stage.sync(&mut scene);
    let everything = SyncStats {
        bytes: 10_000 * (RECT_BYTES + STYLE_BYTES),
        writes: 2,
    };
    expect_upload::<S>(first, everything, "each column once");
    let idle = stage.sync(&mut scene);
    assert_eq!(idle, SyncStats::default(), "no change");

    scene[layer].quads.set_position(ids[5_000], 2.0, 200.0);
    let moved = stage.sync(&mut scene);
    let one_page = SyncStats {
        bytes: PAGE_SLOTS as u64 * RECT_BYTES,
        writes: 1,
    };
    expect_upload::<S>(moved, one_page, "one page of rects");

    let shot = stage.shoot(WHITE);
    expect_draw_calls::<S>(&shot, 10_000_u32.div_ceil(QUADS_A_DRAW));
    assert_eq!(shot.at(0, 200), WHITE, "where it was");
    assert_eq!(shot.at(2, 200), RED, "where it is");
    assert_eq!(shot.at(4, 200), RED, "its neighbour did not move");
}

pub fn moving_a_layer_uploads_no_slot<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(0.0, 0.0, 10.0, 10.0), QuadStyle::fill(RED));
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(5, 5), RED);

    scene[layer].set_offset([20.0, 30.0]);
    let moved = stage.sync(&mut scene);
    expect_upload::<S>(moved, SyncStats::default(), "its place alone");

    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(5, 5), WHITE);
    assert_eq!(shot.at(25, 35), RED);
}

pub fn a_clipped_layer_paints_only_inside_its_clip<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 2.0) else {
        return;
    };
    let mut scene = Scene::new();
    let below = scene.push_layer();
    let above = scene.push_layer();
    let whole = Rect::new(0.0, 0.0, 32.0, 32.0);
    scene[below].quads.insert(whole, QuadStyle::fill(BLUE));
    scene[above].quads.insert(whole, QuadStyle::fill(RED));
    scene[above].set_clip(Some(Rect::new(8.0, 8.0, 16.0, 16.0)));
    stage.sync(&mut scene);

    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(16, 16), RED, "the clip's first pixel");
    assert_eq!(shot.at(47, 47), RED, "and its last");
    assert_eq!(shot.at(15, 15), BLUE, "outside it the layer below shows");
    assert_eq!(shot.at(48, 48), BLUE);

    scene[above].set_clip(None);
    let unclipped = stage.sync(&mut scene);
    expect_upload::<S>(unclipped, SyncStats::default(), "a clip sends nothing");
    assert_eq!(stage.shoot(WHITE).at(2, 2), RED);
}

pub fn the_clip_stays_put_when_its_layer_moves<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(0.0, 0.0, 16.0, 16.0), QuadStyle::fill(RED));
    scene[layer].set_clip(Some(Rect::new(16.0, 16.0, 32.0, 32.0)));
    scene[layer].set_offset([16.0, 16.0]);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(20, 20), RED);
    assert_eq!(shot.at(40, 20), WHITE);

    scene[layer].set_offset([40.0, 16.0]);
    stage.sync(&mut scene);

    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(20, 20), WHITE, "the quad left");
    assert_eq!(shot.at(44, 20), RED, "to where the offset took it");
    assert_eq!(
        shot.at(52, 20),
        WHITE,
        "and the clip cut what went past its edge"
    );
}

pub fn layers_paint_in_the_scene_order_and_leave_when_removed<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let bottom = scene.push_layer();
    let top = scene.push_layer();
    scene[bottom]
        .quads
        .insert(Rect::new(0.0, 0.0, 48.0, 48.0), QuadStyle::fill(RED));
    scene[top]
        .quads
        .insert(Rect::new(32.0, 32.0, 32.0, 32.0), QuadStyle::fill(BLUE));
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(40, 40), BLUE);

    let middle = scene.insert_layer(Some(bottom));
    scene[middle]
        .quads
        .insert(Rect::new(16.0, 16.0, 32.0, 32.0), QuadStyle::fill(GREEN));
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(20, 20), GREEN, "above the layer it was put on");
    assert_eq!(shot.at(40, 40), BLUE, "and below the one made before it");

    scene.remove_layer(top);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(40, 40), GREEN, "the top layer left");

    let again = scene.insert_layer(None);
    scene[again]
        .quads
        .insert(Rect::new(0.0, 0.0, 64.0, 64.0), QuadStyle::fill(BLUE));
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(60, 60), BLUE, "its slot came back under the others");
    assert_eq!(shot.at(40, 40), GREEN);
    assert_eq!(shot.at(4, 4), RED);
}

pub fn a_layer_fades_everything_in_it<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].quads.insert(
        Rect::new(0.0, 0.0, 32.0, 32.0),
        QuadStyle::fill(RED).border(8.0, BLUE),
    );
    scene[layer].set_opacity(0.5);
    stage.sync(&mut scene);

    let half = |channel: u8| (126..=129).contains(&channel);
    let shot = stage.shoot(WHITE);
    let Rgba([r, g, b, a]) = shot.at(16, 16);
    assert!(
        r == 255 && half(g) && half(b) && a == 255,
        "the fill: ({r}, {g}, {b})"
    );
    let Rgba([r, g, b, _]) = shot.at(3, 16);
    assert!(
        half(r) && half(g) && b == 255,
        "the border, with none of the fill under it: ({r}, {g}, {b})"
    );

    scene[layer].set_opacity(1.0);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(16, 16), RED);
}

pub fn a_layer_faded_out_costs_no_draw_call<S: Stage>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let below = scene.push_layer();
    let above = scene.push_layer();
    let most = Rect::new(0.0, 0.0, 32.0, 30.0);
    scene[below].quads.insert(most, QuadStyle::fill(RED));
    scene[above].quads.insert(most, QuadStyle::fill(BLUE));
    scene[above].set_opacity(0.0);

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    expect_draw_calls::<S>(&shot, 1);
    assert_eq!(shot.at(16, 16), RED);

    scene[above].set_opacity(1.0);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    expect_draw_calls::<S>(&shot, 2);
    assert_eq!(shot.at(16, 16), BLUE, "back as it was");
}

pub fn a_removed_quad_leaves_nothing_behind<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let gone = scene[layer]
        .quads
        .insert(Rect::new(10.0, 10.0, 20.0, 20.0), QuadStyle::fill(RED));
    scene[layer]
        .quads
        .insert(Rect::new(40.0, 10.0, 20.0, 20.0), QuadStyle::fill(BLUE));
    stage.sync(&mut scene);

    scene[layer].quads.remove(gone);
    let removed = stage.sync(&mut scene);
    let two_rects = SyncStats {
        bytes: 2 * RECT_BYTES,
        writes: 1,
    };
    expect_upload::<S>(removed, two_rects, "the page with the two quads");

    let shot = stage.shoot(WHITE);
    for (x, y) in [(20, 20), (10, 10), (0, 0), (63, 63)] {
        assert_eq!(shot.at(x, y), WHITE, "({x}, {y})");
    }
    assert_eq!(shot.at(50, 20), BLUE);
}

pub fn later_slots_and_later_layers_paint_on_top<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let below = scene.push_layer();
    let above = scene.push_layer();
    scene[below]
        .quads
        .insert(Rect::new(0.0, 0.0, 30.0, 30.0), QuadStyle::fill(RED));
    scene[below]
        .quads
        .insert(Rect::new(10.0, 10.0, 30.0, 30.0), QuadStyle::fill(BLUE));
    scene[above].quads.insert(
        Rect::new(20.0, 20.0, 30.0, 30.0),
        QuadStyle::fill(Rgba::BLACK),
    );

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    expect_draw_calls::<S>(&shot, 2);
    assert_eq!(shot.at(5, 5), RED);
    assert_eq!(shot.at(15, 15), BLUE, "the later slot covers the earlier");
    assert_eq!(shot.at(25, 25), Rgba::BLACK, "the upper layer covers both");
}

pub fn logical_pixels_scale_with_the_display<S: Stage>() {
    let Some(mut stage) = S::open(128, 128, 2.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(10.0, 10.0, 40.0, 40.0), QuadStyle::fill(RED));

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    assert_eq!(shot.at(18, 18), WHITE);
    assert_eq!(shot.at(20, 20), RED, "the edge lands on a device pixel");
    assert_eq!(shot.at(99, 99), RED);
    assert_eq!(shot.at(100, 100), WHITE);
}

pub fn a_translucent_fill_blends_with_what_is_below<S: Stage>() {
    let Some(mut stage) = S::open(16, 16, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].quads.insert(
        Rect::new(0.0, 0.0, 16.0, 16.0),
        QuadStyle::fill(Rgba::new(255, 0, 0, 128)),
    );

    stage.sync(&mut scene);
    let Rgba([r, g, b, a]) = stage.shoot(WHITE).at(8, 8);

    assert_eq!((r, a), (255, 255));
    assert!(
        (126..=128).contains(&g) && (126..=128).contains(&b),
        "got ({g}, {b})"
    );
}

pub fn a_layer_that_outgrows_its_buffers_is_rebuilt<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(0.0, 0.0, 8.0, 8.0), QuadStyle::fill(RED));
    stage.sync(&mut scene);

    for _ in 0..3_000 {
        scene[layer]
            .quads
            .insert(Rect::new(-50.0, -50.0, 8.0, 8.0), QuadStyle::fill(BLUE));
    }
    scene[layer]
        .quads
        .insert(Rect::new(40.0, 40.0, 8.0, 8.0), QuadStyle::fill(BLUE));

    let grown = stage.sync(&mut scene);
    expect_bytes::<S>(grown, 3_002 * (RECT_BYTES + STYLE_BYTES), "both columns");

    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(4, 4), RED, "the quad from before the rebuild");
    assert_eq!(shot.at(44, 44), BLUE);
    assert_eq!(shot.at(20, 20), WHITE);
}

fn solid_glyph(
    scene: &mut Scene,
    width: u32,
    height: u32,
    coverage: u8,
    color: Rgba,
) -> GlyphStyle {
    let at = scene
        .atlas
        .allocate(width, height)
        .expect("room in the atlas");
    scene
        .atlas
        .write(at, &vec![coverage; (width * height) as usize]);
    GlyphStyle::new(at[0], at[1], at[2], at[3], color)
}

pub fn a_glyph_is_painted_through_the_atlas<S: Stage>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let layer = scene.push_layer();
    let glyph = solid_glyph(&mut scene, 4, 4, 255, BLUE);
    scene[layer]
        .glyphs
        .insert(Rect::new(10.0, 10.0, 4.0, 4.0), glyph);

    let first = stage.sync(&mut scene);
    expect_bytes::<S>(
        first,
        RECT_BYTES + GLYPH_BYTES + 16 * 4,
        "one glyph and the one shelf in use",
    );
    let shot = stage.shoot(WHITE);

    expect_draw_calls::<S>(&shot, 1);
    for (x, y) in [(10, 10), (13, 10), (10, 13), (13, 13)] {
        assert_eq!(shot.at(x, y), BLUE, "({x}, {y})");
    }
    for (x, y) in [(9, 10), (14, 10), (10, 9), (10, 14), (2, 2)] {
        assert_eq!(shot.at(x, y), WHITE, "({x}, {y})");
    }
}

pub fn a_moved_glyph_keeps_its_extent_until_hidden<S: Stage>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let layer = scene.push_layer();
    let style = solid_glyph(&mut scene, 4, 6, 255, BLUE);
    let id = scene[layer]
        .glyphs
        .insert(Rect::new(2.0, 3.0, 4.0, 6.0), style);
    stage.sync(&mut scene);

    scene[layer].glyphs.set_position(id, 12.0, 20.0);
    let moved = stage.sync(&mut scene);
    expect_bytes::<S>(moved, RECT_BYTES, "only the glyph rectangle");
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(2, 3), WHITE, "old position");
    assert_eq!(shot.at(12, 20), BLUE, "new origin");
    assert_eq!(shot.at(15, 25), BLUE, "last pixel");
    assert_eq!(shot.at(16, 25), WHITE, "past the right edge");
    assert_eq!(stage.sync(&mut scene), SyncStats::default(), "idle");

    scene[layer].glyphs.remove(id);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(12, 20), WHITE, "hidden slot");

    scene[layer]
        .glyphs
        .insert(Rect::new(0.0, 0.0, 4.0, 6.0), style);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(0, 0), BLUE, "reused at the origin");
    assert_eq!(shot.at(12, 20), WHITE, "no stale position");
}

pub fn glyph_coverage_scales_the_color<S: Stage>() {
    let Some(mut stage) = S::open(16, 16, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let layer = scene.push_layer();
    let glyph = solid_glyph(&mut scene, 8, 8, 128, Rgba::BLACK);
    scene[layer]
        .glyphs
        .insert(Rect::new(4.0, 4.0, 8.0, 8.0), glyph);

    stage.sync(&mut scene);
    let Rgba([r, g, b, a]) = stage.shoot(WHITE).at(8, 8);

    assert_eq!(a, 255);
    assert!(
        (126..=128).contains(&r) && r == g && g == b,
        "got ({r}, {g}, {b})"
    );
}

pub fn glyphs_paint_above_the_quads_of_their_layer<S: Stage>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let layer = scene.push_layer();
    let glyph = solid_glyph(&mut scene, 4, 4, 255, BLUE);
    scene[layer]
        .glyphs
        .insert(Rect::new(8.0, 8.0, 4.0, 4.0), glyph);
    scene[layer]
        .quads
        .insert(Rect::new(0.0, 0.0, 20.0, 20.0), QuadStyle::fill(RED));

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    expect_draw_calls::<S>(&shot, 2);
    assert_eq!(shot.at(9, 9), BLUE);
    assert_eq!(shot.at(2, 2), RED);
    assert_eq!(shot.at(25, 25), WHITE);
}

pub fn the_atlas_uploads_only_what_changed<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(64, 64);
    let layer = scene.push_layer();
    let glyph = solid_glyph(&mut scene, 4, 4, 255, BLUE);
    let id = scene[layer]
        .glyphs
        .insert(Rect::new(10.0, 10.0, 4.0, 4.0), glyph);
    stage.sync(&mut scene);
    let idle = stage.sync(&mut scene);
    assert_eq!(idle, SyncStats::default(), "no change");

    solid_glyph(&mut scene, 2, 3, 255, BLUE);
    let rasterized = stage.sync(&mut scene);
    let region = SyncStats {
        bytes: 6,
        writes: 1,
    };
    expect_upload::<S>(rasterized, region, "a two by three region");

    scene[layer].glyphs.set_position(id, 30.0, 30.0);
    let moved = stage.sync(&mut scene);
    let one_rect = SyncStats {
        bytes: RECT_BYTES,
        writes: 1,
    };
    expect_upload::<S>(moved, one_rect, "the glyph's rect");
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(11, 11), WHITE, "where it was");
    assert_eq!(shot.at(31, 31), BLUE, "where it is");
}

pub fn glyphs_survive_the_atlas_filling_up<S: Stage>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(64, 256);
    let layer = scene.push_layer();
    let early = solid_glyph(&mut scene, 4, 4, 255, BLUE);
    scene[layer]
        .glyphs
        .insert(Rect::new(2.0, 2.0, 4.0, 4.0), early);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(3, 3), BLUE);

    for _ in 0..3 {
        solid_glyph(&mut scene, 60, 40, 0, BLUE);
    }
    let late = solid_glyph(&mut scene, 10, 30, 255, RED);
    assert!(late.atlas[1] > 64, "far below the first shelf");
    scene[layer]
        .glyphs
        .insert(Rect::new(20.0, 20.0, 4.0, 4.0), late);
    stage.sync(&mut scene);

    let shot = stage.shoot(WHITE);
    assert_eq!(
        shot.at(3, 3),
        BLUE,
        "the glyph from before the atlas filled up"
    );
    assert_eq!(shot.at(21, 21), RED, "a glyph from the rows used later");
    assert_eq!(shot.at(12, 12), WHITE);
}

/// Rasterizes a solid glyph and draws it with its corner at `x`, `y`.
fn show_solid(
    scene: &mut Scene,
    layer: LayerId,
    [x, y]: [f32; 2],
    [width, height]: [u32; 2],
    color: Rgba,
) -> GlyphId {
    let style = solid_glyph(scene, width, height, 255, color);
    let rect = Rect::new(x, y, width as f32, height as f32);
    scene[layer].glyphs.insert(rect, style)
}

pub fn glyphs_keep_their_pixels_when_the_atlas_grows<S: Stage>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene.make_room([4, 4], []).expect("room in a new atlas");
    show_solid(&mut scene, layer, [2.0, 2.0], [4, 4], BLUE);
    show_solid(&mut scene, layer, [100.0, 0.0], [1000, 200], RED);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(3, 3), BLUE);

    let room = scene.make_room([1000, 200], []);
    assert!(matches!(room, Some(Room::Grown)), "{room:?}");
    let late = solid_glyph(&mut scene, 1000, 200, 255, RED);
    scene[layer]
        .glyphs
        .insert(Rect::new(20.0, 20.0, 4.0, 4.0), late);
    stage.sync(&mut scene);

    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(3, 3), BLUE, "drawn before the atlas grew");
    assert_eq!(shot.at(21, 21), RED, "from the rows it gained");
    assert_eq!(shot.at(12, 12), WHITE);
}

pub fn glyphs_keep_their_pixels_when_the_atlas_is_packed<S: Stage>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene.atlas = Atlas::new(1024, 2048);
    let gone = [
        show_solid(&mut scene, layer, [100.0, 0.0], [1000, 90], RED),
        show_solid(&mut scene, layer, [24.0, 2.0], [4, 4], RED),
    ];
    show_solid(&mut scene, layer, [2.0, 2.0], [4, 4], BLUE);
    let last = show_solid(&mut scene, layer, [2.0, 20.0], [20, 6], BLUE);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(21, 25), BLUE);
    let before = scene[layer].glyphs.style(last).expect("still there").atlas;

    for id in gone {
        scene[layer].glyphs.remove(id);
    }
    let room = scene.make_room([1000, 100], []);
    assert!(matches!(room, Some(Room::Packed(_))), "{room:?}");
    let after = scene[layer].glyphs.style(last).expect("still there").atlas;
    assert_ne!(after, before, "the glyph moved in the atlas");
    show_solid(&mut scene, layer, [12.0, 10.0], [4, 4], GREEN);
    stage.sync(&mut scene);

    let shot = stage.shoot(WHITE);
    for (x, y) in [(2, 2), (5, 5), (2, 20), (21, 25)] {
        assert_eq!(shot.at(x, y), BLUE, "({x}, {y})");
    }
    for (x, y) in [(12, 10), (15, 13)] {
        assert_eq!(shot.at(x, y), GREEN, "({x}, {y})");
    }
    for (x, y) in [(24, 2), (6, 6), (22, 25), (2, 26), (16, 14)] {
        assert_eq!(shot.at(x, y), WHITE, "({x}, {y})");
    }
}

pub fn a_glyph_can_go_where_one_left_before_the_atlas_was_packed<S: Stage>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene.atlas = Atlas::new(1024, 4096);
    let tall = show_solid(&mut scene, layer, [100.0, 0.0], [1000, 4000], RED);
    let low = show_solid(&mut scene, layer, [2.0, 2.0], [1020, 60], RED);
    show_solid(&mut scene, layer, [2.0, 2.0], [4, 4], BLUE);
    stage.sync(&mut scene);

    scene[layer].glyphs.remove(tall);
    scene[layer].glyphs.remove(low);
    let room = scene.make_room([1000, 100], []);
    assert!(matches!(room, Some(Room::Packed(_))), "{room:?}");
    assert_eq!(scene.atlas.size(), (1024, 2048), "it shrank");
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(3, 3), BLUE);
    assert_eq!(shot.at(20, 20), WHITE);

    show_solid(&mut scene, layer, [20.0, 20.0], [4, 4], GREEN);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(3, 3), BLUE);
    assert_eq!(shot.at(21, 21), GREEN);
}

pub fn a_glyph_with_no_room_on_screen_comes_back_as_it_was<S: Stage>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene.atlas = Atlas::new(1024, 2048);
    let shown = Rect::new(2.0, 2.0, 4.0, 4.0);
    let id = show_solid(&mut scene, layer, [2.0, 2.0], [4, 4], BLUE);
    stage.sync(&mut scene);

    scene[layer].glyphs.set_rect(id, Rect::default());
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(3, 3), WHITE);
    for shade in 0..40 {
        let color = Rgba::rgb(shade, 200, 0);
        show_solid(&mut scene, layer, [20.0, 20.0], [100, 30], color);
        stage.sync(&mut scene);
    }

    scene[layer].glyphs.set_rect(id, shown);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(3, 3), BLUE);
    assert_eq!(shot.at(21, 21), Rgba::rgb(39, 200, 0), "the last one above");
}

pub fn a_removed_layer_takes_its_glyphs_along<S: Stage>() {
    let Some(mut stage) = S::open(32, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(64, 64);
    let [below, above] = [scene.push_layer(), scene.push_layer()];
    show_solid(&mut scene, below, [2.0, 2.0], [4, 4], BLUE);
    show_solid(&mut scene, above, [12.0, 12.0], [4, 4], RED);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(13, 13), RED);

    scene.remove_layer(above);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(13, 13), WHITE, "it left with its layer");
    assert_eq!(shot.at(3, 3), BLUE);

    let again = scene.push_layer();
    show_solid(&mut scene, again, [20.0, 2.0], [4, 4], GREEN);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(21, 3), GREEN);
    assert_eq!(shot.at(13, 13), WHITE, "nor back with the next one");
}

pub fn a_glyph_blends_with_nothing_past_the_atlas_in_use<S: Stage>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(64, 64);
    let layer = scene.push_layer();
    let mut shown: Vec<_> = (0..3)
        .map(|_| {
            let image = Image::new(64, 64, vec![255; 64 * 64 * 4]).expect("four bytes a texel");
            let image = scene.images.insert(image);
            let picture = ImageStyle::new(image.slot(), [0, 0, 64, 64]);
            let rect = Rect::new(12.0, 12.0, 2.0, 2.0);
            (image, scene[layer].pictures.insert(rect, picture))
        })
        .collect();
    stage.sync(&mut scene);
    stage.shoot(WHITE);
    for (image, picture) in shown.drain(..2) {
        scene[layer].pictures.remove(picture);
        scene.images.remove(image);
    }
    stage.sync(&mut scene);
    stage.shoot(WHITE);

    let glyph = solid_glyph(&mut scene, 4, 4, 255, Rgba::BLACK);
    scene[layer]
        .glyphs
        .insert(Rect::new(4.0, 4.0, 4.0, 4.0), glyph);
    scene[layer].set_transform(Transform::around([0.0, 0.0], 2.0, 0.0));
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    assert_eq!(shot.at(12, 12), Rgba::BLACK, "inside the glyph");
    for (x, y) in [(12, 15), (15, 12)] {
        let Rgba([shade, ..]) = shot.at(x, y);
        assert!(
            (62..=66).contains(&shade),
            "({x}, {y}) is a quarter of the clear texel past the glyph, not {shade}"
        );
    }
}

pub fn text_that_comes_and_goes_never_mixes<S: Stage>() {
    const ROWS: u32 = 6;
    const ROW: u32 = 16;
    const ACROSS: u32 = 240;
    let Some(mut stage) = S::open(ACROSS, ROWS * ROW, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(256, 64);
    let layer = scene.push_layer();
    let letters: Vec<GlyphStyle> = (0..9)
        .map(|at| solid_glyph(&mut scene, 3 + at, 6 + at * 5 % 8, 255, WHITE))
        .collect();
    let mut rows: Vec<Vec<(GlyphId, Rgba)>> = vec![Vec::new(); ROWS as usize];
    let mut seed = 3_u32;
    let mut next = |below: u32| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) % below
    };

    for frame in 0..90 {
        for row in [frame % ROWS, (frame * 5 + 1) % ROWS] {
            for (id, _) in std::mem::take(&mut rows[row as usize]) {
                scene[layer].glyphs.remove(id);
            }
            let mut x = 1;
            while x < ACROSS - 12 * 8 {
                let color = Rgba::rgb(next(200) as u8, next(200) as u8, next(200) as u8);
                for _ in 0..1 + next(7) {
                    let letter = letters[next(9) as usize];
                    let [_, _, width, height] = letter.atlas.map(u32::from);
                    let [left, top] = [x as f32, (row * ROW + 1) as f32];
                    let rect = Rect::new(left, top, width as f32, height as f32);
                    let id = scene[layer]
                        .glyphs
                        .insert(rect, GlyphStyle { color, ..letter });
                    rows[row as usize].push((id, color));
                    x += width + 1;
                }
                x += 9;
            }
        }
        stage.sync(&mut scene);

        let shot = stage.shoot(WHITE);
        for (id, color) in rows.iter().flatten() {
            let Rect { x, y, w, h } = scene[layer].glyphs.rect(*id).expect("still there");
            let [x, y, w, h] = [x, y, w, h].map(|side| side as u32);
            for [x, y] in [[x, y], [x + w - 1, y + h - 1]] {
                let shown = shot.at(x, y);
                let off = (shown.0.iter().zip(color.0)).map(|(a, b)| a.abs_diff(b));
                assert!(
                    off.max() <= Some(1),
                    "frame {frame}, ({x}, {y}): {shown:?} instead of {color:?}"
                );
            }
            for [x, y] in [[x + w, y], [x, y + h], [x, y - 1]] {
                assert_eq!(shot.at(x, y), WHITE, "frame {frame}, ({x}, {y})");
            }
        }
    }
}

pub fn a_translucent_border_shows_the_fill_beneath_it<S: Stage>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].quads.insert(
        Rect::new(4.0, 4.0, 24.0, 24.0),
        QuadStyle::fill(BLUE).border(4.0, Rgba::new(255, 0, 0, 128)),
    );

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    let Rgba([r, g, b, a]) = shot.at(6, 16);
    assert_eq!(
        (g, a),
        (0, 255),
        "red over blue, with no white showing through"
    );
    assert!(
        (127..=129).contains(&r) && (126..=128).contains(&b),
        "got ({r}, {b})"
    );
    assert_eq!(shot.at(16, 16), BLUE, "inside the border");
    assert_eq!(shot.at(1, 16), WHITE, "outside");
}

/// An 8 x 8 image in four quarters, red, green, blue and white, premultiplied by `alpha`.
fn quarters(scene: &mut Scene, alpha: u8) -> ImageId {
    let mut pixels = Vec::with_capacity(8 * 8 * 4);
    for y in 0..8 {
        for x in 0..8 {
            let Rgba([r, g, b, _]) = match (x < 4, y < 4) {
                (true, true) => RED,
                (false, true) => GREEN,
                (true, false) => BLUE,
                (false, false) => WHITE,
            };
            let scale = |channel: u8| (u16::from(channel) * u16::from(alpha) / 255) as u8;
            pixels.extend_from_slice(&[scale(r), scale(g), scale(b), alpha]);
        }
    }
    scene
        .images
        .insert(Image::new(8, 8, pixels).expect("8 x 8 texels"))
}

fn whole(image: ImageId) -> ImageStyle {
    ImageStyle::new(image.slot(), [0, 0, 8, 8])
}

pub fn a_picture_shows_its_image_across_its_rect<S: Stage>() {
    let Some(mut stage) = S::open(64, 80, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = quarters(&mut scene, 255);
    let layer = scene.push_layer();
    scene[layer]
        .pictures
        .insert(Rect::new(8.0, 8.0, 32.0, 32.0), whole(image));

    stage.sync(&mut scene);
    let shot = stage.shoot(Rgba::BLACK);

    expect_draw_calls::<S>(&shot, 1);
    assert_eq!(shot.at(12, 12), RED, "top left");
    assert_eq!(shot.at(35, 12), GREEN, "top right");
    assert_eq!(shot.at(12, 35), BLUE, "bottom left");
    assert_eq!(shot.at(35, 35), WHITE, "bottom right");
    assert_eq!(shot.at(4, 4), Rgba::BLACK, "outside");
    assert_eq!(shot.at(42, 20), Rgba::BLACK, "past the right edge");
}

pub fn a_picture_shows_only_its_source<S: Stage>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = quarters(&mut scene, 255);
    let layer = scene.push_layer();
    let green = ImageStyle::new(image.slot(), [4, 0, 4, 4]);
    scene[layer]
        .pictures
        .insert(Rect::new(0.0, 0.0, 32.0, 32.0), green);

    stage.sync(&mut scene);
    let shot = stage.shoot(Rgba::BLACK);

    for (x, y) in [(1, 1), (30, 1), (1, 30), (30, 30), (16, 16)] {
        assert_eq!(shot.at(x, y), GREEN, "({x}, {y})");
    }
}

pub fn a_rounded_picture_leaves_its_corners_clear<S: Stage>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = quarters(&mut scene, 255);
    let layer = scene.push_layer();
    let rounded = whole(image).radius(16.0);
    scene[layer]
        .pictures
        .insert(Rect::new(8.0, 8.0, 32.0, 32.0), rounded);

    stage.sync(&mut scene);
    let shot = stage.shoot(Rgba::BLACK);

    assert_eq!(shot.at(9, 9), Rgba::BLACK, "outside the circle");
    assert_eq!(shot.at(38, 38), Rgba::BLACK, "outside the circle");
    assert_eq!(shot.at(14, 18), RED, "inside it");
    assert_eq!(shot.at(33, 33), WHITE, "inside it");
}

pub fn only_the_corners_asked_for_of_a_picture_are_round<S: Stage>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = quarters(&mut scene, 255);
    let layer = scene.push_layer();
    let top = whole(image).radius(12.0).corners(Corners::TOP);
    scene[layer]
        .pictures
        .insert(Rect::new(8.0, 8.0, 32.0, 32.0), top);

    stage.sync(&mut scene);
    let shot = stage.shoot(Rgba::BLACK);

    assert_eq!(shot.at(9, 9), Rgba::BLACK, "top left");
    assert_eq!(shot.at(38, 9), Rgba::BLACK, "top right");
    assert_eq!(shot.at(9, 38), BLUE, "bottom left");
    assert_eq!(shot.at(38, 38), WHITE, "bottom right");
}

pub fn pictures_paint_above_quads_and_under_glyphs<S: Stage>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let image = quarters(&mut scene, 255);
    let layer = scene.push_layer();
    let glyph = solid_glyph(&mut scene, 4, 4, 255, BLUE);
    scene[layer]
        .glyphs
        .insert(Rect::new(10.0, 10.0, 4.0, 4.0), glyph);
    let red = ImageStyle::new(image.slot(), [0, 0, 4, 4]);
    scene[layer]
        .pictures
        .insert(Rect::new(4.0, 4.0, 20.0, 20.0), red);
    scene[layer]
        .quads
        .insert(Rect::new(0.0, 0.0, 40.0, 40.0), QuadStyle::fill(GREEN));

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    expect_draw_calls::<S>(&shot, 3);
    assert_eq!(shot.at(11, 11), BLUE, "the glyph on top");
    assert_eq!(shot.at(6, 6), RED, "the picture over the quad");
    assert_eq!(shot.at(30, 30), GREEN, "the quad");
    assert_eq!(shot.at(44, 44), WHITE);
}

pub fn a_translucent_image_blends_with_what_is_below<S: Stage>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = quarters(&mut scene, 128);
    let layer = scene.push_layer();
    scene[layer]
        .pictures
        .insert(Rect::new(0.0, 0.0, 32.0, 32.0), whole(image));

    stage.sync(&mut scene);
    let Rgba([r, g, b, a]) = stage.shoot(WHITE).at(4, 4);

    assert_eq!((r, a), (255, 255), "red over white");
    assert!(
        (126..=128).contains(&g) && g == b,
        "half of the white shows: ({g}, {b})"
    );
}

pub fn an_image_is_uploaded_once_and_a_move_is_one_rect<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = quarters(&mut scene, 255);
    let layer = scene.push_layer();
    let first = scene[layer]
        .pictures
        .insert(Rect::new(0.0, 0.0, 16.0, 16.0), whole(image));
    scene[layer]
        .pictures
        .insert(Rect::new(20.0, 0.0, 16.0, 16.0), whole(image));
    let shown = stage.sync(&mut scene);
    expect_bytes::<S>(
        shown,
        2 * (RECT_BYTES + STYLE_BYTES) + 8 * 8 * 4,
        "two pictures and the image once",
    );

    scene[layer].pictures.set_position(first, 40.0, 40.0);
    let moved = stage.sync(&mut scene);
    expect_upload::<S>(
        moved,
        SyncStats {
            bytes: 2 * RECT_BYTES,
            writes: 1,
        },
        "the page of two rects, no pixels",
    );
    let shot = stage.shoot(Rgba::BLACK);
    assert_eq!(shot.at(2, 2), Rgba::BLACK, "where it was");
    assert_eq!(shot.at(42, 42), RED, "where it is");
    assert_eq!(shot.at(22, 2), RED, "the other one");
}

pub fn a_picture_of_a_removed_image_draws_nothing<S: Stage>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = quarters(&mut scene, 255);
    let layer = scene.push_layer();
    scene[layer]
        .pictures
        .insert(Rect::new(0.0, 0.0, 32.0, 32.0), whole(image));
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(Rgba::BLACK).at(4, 4), RED);

    scene.images.remove(image);
    let replaced = quarters(&mut scene, 255);
    assert_eq!(replaced.slot(), image.slot(), "the slot is given out again");
    scene.images.remove(replaced);
    stage.sync(&mut scene);

    assert_eq!(stage.shoot(Rgba::BLACK).at(4, 4), Rgba::BLACK);
}

pub fn a_layer_fades_and_clips_its_pictures<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = quarters(&mut scene, 255);
    let layer = scene.push_layer();
    scene[layer]
        .pictures
        .insert(Rect::new(0.0, 0.0, 64.0, 64.0), whole(image));
    scene[layer].set_opacity(0.5);
    scene[layer].set_clip(Some(Rect::new(0.0, 0.0, 16.0, 64.0)));

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    let Rgba([r, g, b, _]) = shot.at(4, 4);
    assert!(
        r == 255 && (126..=129).contains(&g) && g == b,
        "half red over white: ({r}, {g}, {b})"
    );
    assert_eq!(shot.at(40, 4), WHITE, "clipped");
}

pub fn a_scaled_layer_grows_around_its_pivot<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(20.0, 20.0, 10.0, 10.0), QuadStyle::fill(RED));
    scene[layer].set_offset([4.0, 0.0]);
    scene[layer].set_transform(Transform::around([29.0, 25.0], 2.0, 0.0));

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    assert_eq!(shot.at(20, 16), RED, "the grown top left");
    assert_eq!(shot.at(38, 34), RED, "the grown bottom right");
    assert_eq!(shot.at(18, 14), WHITE, "outside");
    assert_eq!(shot.at(40, 36), WHITE, "outside");
}

pub fn a_turned_layer_turns_its_quads<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(12.0, 28.0, 40.0, 8.0), QuadStyle::fill(BLUE));
    scene[layer].set_transform(Transform::around(
        [32.0, 32.0],
        1.0,
        std::f32::consts::FRAC_PI_2,
    ));

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    assert_eq!(shot.at(32, 14), BLUE, "the bar now stands upright");
    assert_eq!(shot.at(32, 49), BLUE);
    assert_eq!(shot.at(14, 32), WHITE, "where its left end was");
    assert_eq!(shot.at(49, 32), WHITE, "where its right end was");
}

pub fn a_transform_uploads_no_slot<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    for x in 0..8 {
        scene[layer].quads.insert(
            Rect::new(x as f32 * 8.0, 0.0, 6.0, 6.0),
            QuadStyle::fill(RED),
        );
    }
    stage.sync(&mut scene);

    scene[layer].set_transform(Transform::around([32.0, 32.0], 0.5, 0.0));
    let turned = stage.sync(&mut scene);

    expect_upload::<S>(turned, SyncStats::default(), "its place alone");
}

/// A track of two places, `gone` minutes into the hour it takes; steps so long stand still in a test.
fn halfway(gone: u64, from: Placement, to: Placement) -> Option<Track> {
    let start = Instant::now().checked_sub(Duration::from_secs(60 * gone))?;
    Some(Track::new(start, Duration::from_secs(3600), vec![from, to]))
}

fn at(x: f32) -> Placement {
    Placement {
        offset: [x, 0.0],
        ..Placement::default()
    }
}

pub fn a_layer_on_a_track_is_drawn_on_its_way<S: Stage>() {
    let (Some(mut stage), Some(track)) = (S::open(80, 16, 1.0), halfway(6, at(0.0), at(100.0)))
    else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let square = Rect::new(0.0, 0.0, 20.0, 16.0);
    scene[layer].quads.insert(square, QuadStyle::fill(BLUE));
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(2, 8), BLUE);

    scene.play(layer, track);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    assert_eq!(shot.at(20, 8), BLUE, "a tenth of the way, from 10 to 30");
    assert_eq!(shot.at(7, 8), WHITE, "where it was");
    assert_eq!(shot.at(33, 8), WHITE);
    let hit = scene.hit_test(20.0, 8.0);
    assert_eq!(hit.map(|hit| hit.layer), Some(layer), "touched where it is");
    assert!(scene.hit_test(2.0, 8.0).is_none());
}

pub fn a_clip_goes_along_the_track_of_its_layer<S: Stage>() {
    let clipped = |x: f32| Placement {
        clip: Some(Rect::new(x, 0.0, 10.0, 16.0)),
        ..at(x)
    };
    let (Some(mut stage), Some(track)) = (
        S::open(80, 16, 1.0),
        halfway(6, clipped(0.0), clipped(100.0)),
    ) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let square = Rect::new(0.0, 0.0, 40.0, 16.0);
    scene[layer].quads.insert(square, QuadStyle::fill(BLUE));
    scene[layer].place(clipped(0.0));
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(12, 8), WHITE, "cut at ten");

    scene.play(layer, track);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    assert_eq!(shot.at(15, 8), BLUE, "ten wide, from 10 to 20");
    assert_eq!(shot.at(7, 8), WHITE);
    assert_eq!(shot.at(24, 8), WHITE, "still cut");
}

pub fn a_track_that_ended_leaves_its_layer_at_the_last_place<S: Stage>() {
    let (Some(mut stage), Some(track)) = (S::open(80, 16, 1.0), halfway(61, at(0.0), at(40.0)))
    else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let square = Rect::new(0.0, 0.0, 20.0, 16.0);
    scene[layer].quads.insert(square, QuadStyle::fill(BLUE));
    scene.play(layer, track);

    for _ in 0..2 {
        stage.sync(&mut scene);
        let shot = stage.shoot(WHITE);
        assert_eq!(shot.at(50, 8), BLUE);
        assert_eq!(shot.at(10, 8), WHITE);
    }
}

pub fn a_layer_placed_again_leaves_its_track<S: Stage>() {
    let (Some(mut stage), Some(track)) = (S::open(80, 16, 1.0), halfway(6, at(0.0), at(100.0)))
    else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let square = Rect::new(0.0, 0.0, 20.0, 16.0);
    scene[layer].quads.insert(square, QuadStyle::fill(BLUE));
    scene.play(layer, track);
    stage.sync(&mut scene);

    scene[layer].place(at(50.0));
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    assert_eq!(shot.at(60, 8), BLUE);
    assert_eq!(shot.at(20, 8), WHITE, "off the track");
    assert!(!scene.is_playing());
}

/// Boxes of every kind in a layer that is stretched, or as large in one that is not.
fn furnish(scene: &mut Scene, stretch: [f32; 2], is_stretched: bool) {
    let layer = scene.push_layer();
    let [wider, taller] = stretch;
    let styles = [
        QuadStyle::shadow(Rgba::new(0, 0, 0, 160), 6.0).radius(12.0),
        QuadStyle::fill(BLUE).radius(12.0).border(3.0, GREEN),
        QuadStyle::gradient(RED, WHITE, 0.0),
        QuadStyle::fill(GREEN).radius(40.0),
        QuadStyle::fill(RED),
    ];
    let rects = [
        Rect::new(10.0, 10.0, 60.0, 44.0),
        Rect::new(10.0, 8.0, 60.0, 44.0),
        Rect::new(100.0, 10.0, 30.0, 30.0),
        Rect::new(10.0, 80.0, 50.0, 14.0),
        Rect::new(90.0, 80.0, 40.0, 0.0),
    ];
    for (rect, style) in rects.into_iter().zip(styles) {
        let (w, h) = (rect.w + wider, rect.h + taller);
        let rect = match is_stretched {
            true => rect,
            false => Rect { w, h, ..rect },
        };
        scene[layer].quads.insert(rect, style);
    }
    if is_stretched {
        scene[layer].set_stretch(stretch);
    }
}

pub fn a_stretched_layer_looks_as_one_with_larger_boxes<S: Stage>() {
    for stretch in [[20.0, 16.0], [0.0, 24.5], [-12.0, 6.0]] {
        let drawn = [true, false].map(|is_stretched| {
            let mut stage = S::open(170, 140, 1.0)?;
            let mut scene = Scene::new();
            furnish(&mut scene, stretch, is_stretched);
            stage.sync(&mut scene);
            Some(stage.shoot(WHITE))
        });
        let [Some(stretched), Some(larger)] = drawn else {
            return;
        };
        let slack = match S::COUNTS_UPLOADS {
            true => 0,
            false => COMPOSITOR_SLACK,
        };
        for (x, y) in (0..140).flat_map(|y| (0..170).map(move |x| (x, y))) {
            let (Rgba(here), Rgba(there)) = (stretched.at(x, y), larger.at(x, y));
            let near = here.iter().zip(there).all(|(a, b)| a.abs_diff(b) <= slack);
            assert!(near, "{stretch:?} at {x}, {y}: {here:?} and {there:?}");
        }
        assert_ne!(
            stretched.at(100, 83),
            WHITE,
            "a box with no height of its own"
        );
    }
}

pub fn a_box_stretches_along_the_track_of_its_layer<S: Stage>() {
    let stretched = |by: f32| Placement {
        stretch: [by, 0.0],
        ..Placement::default()
    };
    let way = halfway(6, stretched(0.0), stretched(100.0));
    let (Some(mut stage), Some(track)) = (S::open(160, 40, 1.0), way) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let shadow = QuadStyle::shadow(GREEN, 2.0);
    (scene[layer].quads).insert(Rect::new(0.0, 20.0, 20.0, 20.0), shadow);
    (scene[layer].quads).insert(Rect::new(0.0, 0.0, 20.0, 16.0), QuadStyle::fill(BLUE));
    (scene[layer].quads).insert(Rect::new(0.0, 0.0, 0.0, 10.0), QuadStyle::fill(RED));
    scene.play(layer, track);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    assert_eq!(shot.at(27, 13), BLUE, "a tenth of the way, 30 wide");
    assert_eq!(shot.at(33, 13), WHITE);
    assert_eq!(shot.at(7, 5), RED, "10 wide, from nothing");
    assert_eq!(shot.at(13, 5), BLUE);
    expect_near(&shot, (26, 30), GREEN, "the shadow as well");
    expect_near(&shot, (35, 30), WHITE, "past the shadow");
    let hit = scene.hit_test(27.0, 13.0);
    assert_eq!(hit.map(|hit| hit.layer), Some(layer), "touched where it is");
    assert!(scene.hit_test(33.0, 13.0).is_none());

    scene[layer].place(Placement::default());
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(18, 13), BLUE);
    assert_eq!(shot.at(22, 13), WHITE, "off the track");
    assert_eq!(shot.at(3, 5), BLUE, "nothing again");
}

pub fn a_removed_layer_takes_its_pictures_along<S: Stage>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = quarters(&mut scene, 255);
    let layer = scene.push_layer();
    let square = Rect::new(8.0, 8.0, 32.0, 32.0);
    scene[layer].pictures.insert(square, whole(image));
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(12, 12), RED);

    scene.remove_layer(layer);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(12, 12), WHITE);
}

struct Random(u32);

impl Random {
    fn below(&mut self, limit: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % limit
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> T {
        from[self.below(from.len() as u32) as usize]
    }

    fn color(&mut self) -> Rgba {
        let [r, g, b] = [0; 3].map(|_| self.below(220) as u8);
        Rgba::new(r, g, b, self.pick(&[255, 255, 90]))
    }

    fn at(&mut self) -> [f32; 2] {
        [self.below(180) as f32, self.below(140) as f32]
    }
}

/// The ids of what a layer has, for changing it later.
#[derive(Default)]
struct Held {
    quads: Vec<QuadId>,
    glyphs: Vec<Vec<GlyphId>>,
    pictures: Vec<PictureId>,
}

/// Letters whose texels tell their place in them.
fn rasterize_letters(scene: &mut Scene) -> Vec<GlyphStyle> {
    let letter = |at: u32| {
        let (width, height) = (3 + at, 5 + at * 5 % 8);
        let region = scene.atlas.allocate(width, height).expect("room");
        let texels = (0..width * height).map(|texel| (60 + texel * (7 + at) % 196) as u8);
        scene.atlas.write(region, &texels.collect::<Vec<_>>());
        let [x, y, w, h] = region;
        GlyphStyle::new(x, y, w, h, Rgba::BLACK)
    };
    (0..9).map(letter).collect()
}

fn change_at_random(
    scene: &mut Scene,
    layers: &mut Vec<(LayerId, Held)>,
    letters: &mut Vec<GlyphStyle>,
    image: ImageId,
    random: &mut Random,
) {
    let act = random.below(20);
    if layers.is_empty() || (act == 0 && layers.len() < 6) {
        let below = random.below(layers.len() as u32 + 1) as usize;
        let above = below.checked_sub(1).map(|at| layers[at].0);
        let id = scene.insert_layer(above);
        layers.insert(below, (id, Held::default()));
        return;
    }
    let which = random.below(layers.len() as u32) as usize;
    let (id, held) = &mut layers[which];
    let layer = &mut scene[*id];
    let [x, y] = random.at();
    let drop = |many: usize, random: &mut Random| random.below(many as u32) as usize;
    match act {
        1 => {
            let (id, _) = layers.remove(which);
            scene.remove_layer(id);
        }
        2 => layer.set_offset([x - 90.0, y - 70.0]),
        3 => layer.set_opacity(random.pick(&[0.0, 0.5, 1.0])),
        4 => layer.set_clip((random.below(2) == 0).then(|| Rect::new(x, y, 70.0, 50.0))),
        5 => layer.set_transform(match random.below(3) {
            0 => Transform::around([x, y], 0.5, 0.0),
            1 => Transform::around([x, y], 1.0, std::f32::consts::FRAC_PI_2),
            _ => Transform::IDENTITY,
        }),
        6 if !held.quads.is_empty() => {
            let at = drop(held.quads.len(), random);
            layer.quads.remove(held.quads.swap_remove(at));
        }
        7 if !held.quads.is_empty() => {
            let at = held.quads[drop(held.quads.len(), random)];
            layer.quads.set_style(at, QuadStyle::fill(random.color()));
            layer.quads.set_position(at, x, y);
        }
        8 | 9 => {
            let size = [0; 2].map(|_| 4.0 + random.below(40) as f32);
            let style = QuadStyle::fill(random.color()).radius(random.pick(&[0.0, 3.0]));
            let rect = Rect::new(x, y, size[0], size[1]);
            held.quads.push(layer.quads.insert(rect, style));
        }
        10 | 11 if !held.glyphs.is_empty() => {
            let at = drop(held.glyphs.len(), random);
            for glyph in held.glyphs.swap_remove(at) {
                layer.glyphs.remove(glyph);
            }
        }
        12 if !held.glyphs.is_empty() => {
            let color = random.color();
            for glyph in &held.glyphs[drop(held.glyphs.len(), random)] {
                let style = layer.glyphs.style(*glyph).expect("still there");
                layer
                    .glyphs
                    .set_style(*glyph, GlyphStyle { color, ..style });
            }
        }
        13 => {
            let rect = Rect::new(x, y, 24.0, 16.0);
            held.pictures
                .push(layer.pictures.insert(rect, whole(image)));
        }
        14 if !held.pictures.is_empty() => {
            let at = drop(held.pictures.len(), random);
            layer.pictures.remove(held.pictures.swap_remove(at));
        }
        15 if random.below(6) == 0 => {
            scene.make_room([40, 40], []).expect("room");
            *letters = rasterize_letters(scene);
        }
        16 => {
            let wider = random.pick(&[0.0, 0.0, 14.0, -6.0]);
            layer.set_stretch([wider, random.pick(&[0.0, 0.0, 21.0, -3.0])]);
        }
        _ => {
            let color = random.color();
            let mut end = x;
            let word = (0..1 + random.below(9)).map(|_| {
                let letter = random.pick(letters);
                let [_, _, width, height] = letter.atlas.map(f32::from);
                let rect = Rect::new(end, y, width, height);
                end += width + random.pick(&[0.0, 1.0, 1.0, 3.0]);
                layer.glyphs.insert(rect, GlyphStyle { color, ..letter })
            });
            held.glyphs.push(word.collect());
        }
    }
}

/// The same scene, as one that never changed and that stretches nothing.
fn copy_of(scene: &Scene) -> Scene {
    let mut copy = Scene::new();
    let (width, height) = scene.atlas.size();
    copy.atlas = Atlas::new(width, height);
    let all = copy.atlas.allocate(width, height).expect("as large");
    copy.atlas.write(all, scene.atlas.pixels());
    quarters(&mut copy, 255);
    for id in scene.order() {
        let (from, to) = (&scene[*id], copy.push_layer());
        let to = &mut copy[to];
        let place = from.placement();
        let [wider, taller] = place.stretch;
        let stretched = |rect: &Rect| match *rect == Rect::default() {
            true => *rect,
            false => Rect::new(rect.x, rect.y, rect.w + wider, rect.h + taller),
        };
        let stretch = [0.0; 2];
        to.place(Placement { stretch, ..place });
        for (rect, style) in from.quads.rects().iter().zip(from.quads.styles()) {
            to.quads.insert(stretched(rect), *style);
        }
        for (rect, style) in from.pictures.rects().iter().zip(from.pictures.styles()) {
            to.pictures.insert(stretched(rect), *style);
        }
        for (rect, style) in from.glyphs.rects().iter().zip(from.glyphs.styles()) {
            to.glyphs.insert(*rect, *style);
        }
    }
    copy
}

pub fn random_changes_look_as_if_drawn_anew<S: Stage>() {
    const WIDTH: u32 = 200;
    const HEIGHT: u32 = 160;
    let slack = match S::COUNTS_UPLOADS {
        true => 0,
        false => COMPOSITOR_SLACK,
    };
    for seed in 1..=4 {
        let Some(mut stage) = S::open(WIDTH, HEIGHT, 1.0) else {
            return;
        };
        let mut random = Random(seed);
        let mut scene = Scene::new();
        scene.atlas = Atlas::new(256, 64);
        let mut letters = rasterize_letters(&mut scene);
        let image = quarters(&mut scene, 255);
        let mut layers = Vec::new();
        for round in 0..60 {
            for _ in 0..1 + random.below(6) {
                change_at_random(&mut scene, &mut layers, &mut letters, image, &mut random);
            }
            stage.sync(&mut scene);
            let shot = stage.shoot(WHITE);
            if round % 6 != 5 {
                continue;
            }
            let mut fresh = S::open(WIDTH, HEIGHT, 1.0).expect("it opened before");
            fresh.sync(&mut copy_of(&scene));
            let anew = fresh.shoot(WHITE);
            for (x, y) in (0..HEIGHT).flat_map(|y| (0..WIDTH).map(move |x| (x, y))) {
                let (Rgba(here), Rgba(there)) = (shot.at(x, y), anew.at(x, y));
                let mut channels = here.iter().zip(there);
                assert!(
                    channels.all(|(a, b)| a.abs_diff(b) <= slack),
                    "seed {seed}, round {round}, ({x}, {y}): {here:?} and {there:?} anew",
                );
            }
        }
    }
}

const CLEAR: Rgba = Rgba::TRANSPARENT;

/// A red box all over, under a layer with a guest of number 3 in the box given.
fn hosting(place: Rect, style: QuadStyle) -> (Scene, LayerId) {
    let mut scene = Scene::new();
    let [below, middle] = [(); 2].map(|()| scene.push_layer());
    let whole = Rect::new(0.0, 0.0, 40.0, 40.0);
    scene[below].quads.insert(whole, QuadStyle::fill(RED));
    let place = scene[middle].quads.insert(place, style);
    scene[middle].set_guest(Some((3, place)));
    (scene, middle)
}

pub fn a_guest_that_is_open_leaves_a_hole_as_round_as_its_box<S: Stage>() {
    let Some(mut stage) = S::open(40, 40, 1.0) else {
        return;
    };
    let style = QuadStyle::default().radius(8.0).corners(Corners::TOP);
    let (mut scene, middle) = hosting(Rect::new(10.0, 10.0, 20.0, 20.0), style);
    let own = Rect::new(8.0, 8.0, 10.0, 10.0);
    scene[middle].quads.insert(own, QuadStyle::fill(BLUE));
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!([shot.at(20, 20), shot.at(12, 12)], [RED, BLUE], "not yet");

    stage.open_guest(3, true);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(20, 20), CLEAR);
    assert_eq!(shot.at(15, 15), CLEAR, "over what is the layer's own");
    assert_eq!(shot.at(9, 9), BLUE, "beside it");
    assert_eq!(shot.at(28, 11), RED, "outside of a round corner");
    assert_eq!(shot.at(29, 29), CLEAR, "a square one");
    assert_eq!(shot.at(31, 20), RED);

    stage.open_guest(3, false);
    assert_eq!(stage.shoot(WHITE).at(20, 20), RED, "closed again");
}

pub fn what_is_over_a_guest_is_over_its_hole<S: Stage>() {
    let Some(mut stage) = S::open(40, 40, 1.0) else {
        return;
    };
    let (mut scene, _) = hosting(Rect::new(10.0, 10.0, 20.0, 20.0), QuadStyle::default());
    let above = scene.push_layer();
    let half = QuadStyle::fill(Rgba::new(0, 0, 255, 128));
    scene[above]
        .quads
        .insert(Rect::new(20.0, 20.0, 20.0, 20.0), QuadStyle::fill(GREEN));
    scene[above]
        .quads
        .insert(Rect::new(0.0, 12.0, 14.0, 4.0), half);
    stage.sync(&mut scene);
    stage.open_guest(3, true);
    let shot = stage.shoot(WHITE);
    assert_eq!([shot.at(15, 25), shot.at(25, 25)], [CLEAR, GREEN]);
    assert_eq!(shot.at(35, 35), GREEN);
    let Rgba([red, _, blue, alpha]) = shot.at(12, 14);
    assert_eq!([red, blue, alpha], [0, 128, 128], "half over nothing");
}

pub fn a_hole_fades_moves_and_is_cut_with_its_layer<S: Stage>() {
    let Some(mut stage) = S::open(40, 40, 1.0) else {
        return;
    };
    let (mut scene, middle) = hosting(Rect::new(10.0, 10.0, 20.0, 20.0), QuadStyle::default());
    stage.open_guest(3, true);
    scene[middle].set_opacity(0.5);
    stage.sync(&mut scene);
    let Rgba([red, _, _, alpha]) = stage.shoot(WHITE).at(20, 20);
    assert!(
        red.abs_diff(128) < 2 && alpha.abs_diff(128) < 2,
        "{red} {alpha}"
    );

    scene[middle].set_opacity(1.0);
    scene[middle].set_offset([5.0, -10.0]);
    scene[middle].set_clip(Some(Rect::new(0.0, 0.0, 40.0, 8.0)));
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!([shot.at(16, 2), shot.at(34, 7)], [CLEAR, CLEAR]);
    assert_eq!([shot.at(13, 2), shot.at(20, 9)], [RED, RED]);

    scene[middle].set_opacity(0.0);
    stage.sync(&mut scene);
    assert_eq!(stage.shoot(WHITE).at(16, 2), RED, "nothing of it");
}
