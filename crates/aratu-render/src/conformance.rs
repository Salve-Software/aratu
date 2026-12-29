//! Pixel tests that every backend must pass.

pub mod blends;
pub mod boxes;
pub mod clips;
pub mod corners;
pub mod glyphs;
pub mod gradients;
pub mod holes;
pub mod inner_shadows;
pub mod layers;
pub mod masks;
pub mod pictures;
pub mod random;
pub mod tracks;
pub mod uploads;

use aratu_scene::{Image, Rgba, Scene};

use crate::SyncStats;

const WHITE: Rgba = Rgba::WHITE;
const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);
const GREEN: Rgba = Rgba::rgb(0, 255, 0);

const RECT_BYTES: u64 = 16;
const STYLE_BYTES: u64 = 16;
const GLYPH_BYTES: u64 = 16;
// Core Animation antialiases a round corner differently depending on what it draws with it.
const COMPOSITOR_SLACK: u8 = 24;
// GPUs round the interpolated positions of gradients, blurs and split corners differently.
const SMOOTH_SLACK: u8 = 6;

/// A frame read back from the GPU, in RGBA, top to bottom.
pub struct Screenshot {
    pub pixels: Vec<u8>,
    pub width: u32,
    pub draw_calls: u32,
}

impl Screenshot {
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

/// An offscreen backend under test; `open` returns `None` when there is no GPU.
pub trait TestBackend: Sized {
    /// Set to `false` in a backend that cannot count uploads and draw calls.
    const COUNTS_UPLOADS: bool = true;

    fn open(width: u32, height: u32, scale: f32) -> Option<Self>;

    /// Syncs the scene and draws one frame, so that the next one has nothing to upload.
    fn sync(&mut self, scene: &mut Scene) -> SyncStats;

    fn screenshot(&mut self, clear: Rgba) -> Screenshot;

    /// Puts an image where the backend reads it best, as the platform does with a decoded one.
    fn place(image: Image) -> Image {
        image
    }

    /// Shows or hides the hole of a native view, in the backends that use holes.
    fn set_hole(&mut self, view: u32, open: bool) {
        let _ = (view, open);
        unimplemented!("a backend that leaves holes does this");
    }
}

fn expect_upload<S: TestBackend>(actual: SyncStats, expected: SyncStats, what: &str) {
    if S::COUNTS_UPLOADS {
        assert_eq!(actual, expected, "{what}");
    }
}

fn expect_bytes<S: TestBackend>(actual: SyncStats, expected: u64, what: &str) {
    if S::COUNTS_UPLOADS {
        assert_eq!(actual.bytes, expected, "{what}");
    }
}

fn expect_draw_calls<S: TestBackend>(shot: &Screenshot, most: u32) {
    if S::COUNTS_UPLOADS {
        let calls = shot.draw_calls;
        assert!((1..=most).contains(&calls), "{calls} draws, not {most}");
    }
}

/// Declares one `#[test]` per conformance case, for a backend.
#[macro_export]
macro_rules! conformance_tests {
    ($stage:ty) => {
        $crate::conformance_tests!(@cases $stage, boxes;
            a_quad_has_a_fill_a_border_and_round_corners
            only_the_corners_asked_for_are_round
            a_radius_past_half_the_box_makes_a_pill
            boxes_of_every_kind_paint_in_the_order_of_their_slots
            what_a_box_over_everything_hides_shows_once_it_leaves
            boxes_that_hide_others_look_as_if_each_was_drawn_whole
            a_removed_quad_leaves_nothing_behind
            later_slots_and_later_layers_paint_on_top
            logical_pixels_scale_with_the_display
            a_translucent_fill_blends_with_what_is_below
            a_translucent_border_shows_the_fill_beneath_it
        );
        $crate::conformance_tests!(@cases $stage, corners;
            each_corner_of_a_box_looks_as_if_all_had_its_radius
            a_corner_as_large_as_its_box_is_a_quarter_of_a_circle
            an_arc_gets_long_as_its_layer_gets_narrower
        );
        $crate::conformance_tests!(@cases $stage, blends;
            a_shadow_fades_over_its_blur
            a_shadow_has_the_corners_of_its_box
            a_slot_shows_whatever_comes_after_a_shadow_or_a_gradient
        );
        $crate::conformance_tests!(@cases $stage, inner_shadows;
            an_inner_shadow_fades_from_the_edges_of_its_box
            an_inner_shadow_is_of_all_around_a_hole
            the_corners_of_an_inner_shadow_go_along_those_of_its_box
        );
        $crate::conformance_tests!(@cases $stage, gradients;
            a_gradient_goes_from_one_color_to_the_other
            a_gradient_follows_its_angle_and_its_box
            a_gradient_that_fades_keeps_its_color
            a_gradient_goes_through_all_its_colors
            a_line_between_two_points_is_straight_or_stretched_with_its_box
            a_gradient_looks_the_same_wherever_its_colors_are_kept
            a_gradient_that_changes_in_each_frame_looks_as_it_is_now
        );
        $crate::conformance_tests!(@cases $stage, uploads;
            moving_one_quad_uploads_one_page
            moving_a_layer_uploads_no_slot
            a_layer_that_outgrows_its_buffers_is_rebuilt
            a_transform_uploads_no_slot
        );
        $crate::conformance_tests!(@cases $stage, layers;
            a_clipped_layer_paints_only_inside_its_clip
            the_clip_stays_put_when_its_layer_moves
            layers_paint_in_the_scene_order_and_leave_when_removed
            layers_that_change_places_cover_each_other_the_other_way
            a_layer_fades_everything_in_it
            a_layer_faded_out_costs_no_draw_call
            a_scaled_layer_grows_around_its_pivot
            a_layer_may_grow_by_more_across_than_down
            a_mirrored_layer_shows_its_quads_the_other_way_round
            a_turned_layer_turns_its_quads
        );
        $crate::conformance_tests!(@cases $stage, tracks;
            a_layer_on_a_track_is_drawn_on_its_way
            a_clip_goes_along_the_track_of_its_layer
            a_box_that_moves_or_comes_goes_along_the_track
            a_track_that_repeats_is_drawn_on_its_way_in_any_turn
            a_track_that_ended_leaves_its_layer_at_the_last_place
            a_layer_placed_again_leaves_its_track
            a_stretched_layer_looks_as_one_with_larger_boxes
            a_box_stretches_along_the_track_of_its_layer
        );
    };
    (glyphs $stage:ty) => {
        $crate::conformance_tests!(@cases $stage, glyphs;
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
        $crate::conformance_tests!(@cases $stage, pictures;
            a_picture_shows_its_image_across_its_rect
            a_picture_shows_only_its_source
            pictures_side_by_side_leave_nothing_between_them
            a_rounded_picture_leaves_its_corners_clear
            only_the_corners_asked_for_of_a_picture_are_round
            a_box_that_shows_an_image_looks_as_a_picture_of_it
            a_box_that_shows_an_image_is_painted_in_the_order_of_the_boxes
            pictures_paint_above_quads_and_under_glyphs
            a_translucent_image_blends_with_what_is_below
            an_image_is_uploaded_once_and_a_move_is_one_rect
            a_picture_of_a_removed_image_draws_nothing
            an_image_that_changes_in_part_is_sent_in_part
            an_image_where_the_backend_keeps_it_changes_in_part
            a_removed_picture_gets_no_size_from_the_stretch_of_its_layer
            a_picture_is_cut_anew_where_its_layer_changes_its_shape
            a_picture_is_cut_along_the_track_of_its_layer
            a_layer_fades_and_clips_its_pictures
            a_removed_layer_takes_its_pictures_along
        );
        $crate::conformance_tests!(@cases $stage, corners;
            each_corner_of_a_picture_looks_as_if_all_had_its_radius
        );
        $crate::conformance_tests!(@cases $stage, random;
            random_changes_look_as_if_drawn_anew
        );
    };
    (clips $stage:ty) => {
        $crate::conformance_tests!(@cases $stage, clips;
            a_round_clip_cuts_as_a_round_box_ends
            a_corner_in_part_out_of_sight_is_cut_where_it_was
            a_round_clip_cuts_boxes_of_every_kind
            what_is_cut_and_fades_shows_what_is_below
            corners_of_two_boxes_are_each_cut_as_its_own
            a_round_clip_goes_along_the_track_of_its_layer
            corners_that_leave_along_a_track_are_cut_until_they_do
            a_round_clip_cuts_pictures
            a_round_clip_cuts_glyphs
        );
    };
    (masks $stage:ty) => {
        $crate::conformance_tests!(@cases $stage, masks;
            what_a_shape_leaves_clear_is_not_seen
            what_is_in_a_mask_shows_as_much_as_its_shape_is_opaque
            what_is_covered_in_a_mask_does_not_show_through
            a_shape_may_be_opaque_in_the_middle_and_clear_around
            a_mask_whose_shape_is_empty_shows_nothing
            a_shape_fades_along_a_gradient
            a_shape_that_fades_takes_all_along_at_once
            a_shape_and_its_content_move_apart
            a_mask_in_another_shows_what_both_do
            a_mask_is_drawn_between_what_is_under_and_over_it
            what_leaves_a_mask_is_seen_whole
            a_mask_goes_along_the_tracks_of_its_layers
            what_is_behind_letters_shows_through_them
            a_picture_shows_through_another
        );
    };
    (uneven $stage:ty) => {
        $crate::conformance_tests!(@cases $stage, layers;
            a_box_scaled_by_axis_looks_as_one_of_its_size
        );
        $crate::conformance_tests!(@cases $stage, gradients;
            a_gradient_is_scaled_by_axis_with_its_box
        );
        $crate::conformance_tests!(@cases $stage, pictures;
            a_picture_scaled_by_axis_has_the_corners_of_one_of_its_size
        );
    };
    (looks $stage:ty) => {
        $crate::conformance_tests!(@cases $stage, boxes;
            what_is_hidden_or_out_of_sight_costs_no_draw_call
        );
    };
    (holes $stage:ty) => {
        $crate::conformance_tests!(@cases $stage, holes;
            a_native_view_shows_through_a_hole_as_round_as_its_box
            what_is_over_a_native_view_covers_its_hole
            a_hole_fades_moves_and_is_cut_with_its_layer
        );
        $crate::conformance_tests!(@cases $stage, clips;
            a_hole_is_cut_along_a_round_clip
        );
    };
    (@cases $stage:ty, $about:ident; $($case:ident)*) => {
        $(
            #[test]
            fn $case() {
                $crate::conformance::$about::$case::<$stage>();
            }
        )*
    };
}

fn expect_near(shot: &Screenshot, (x, y): (u32, u32), expected: Rgba, what: &str) {
    let shown = shot.at(x, y);
    let off = (shown.0.iter().zip(expected.0)).map(|(a, b)| a.abs_diff(b));
    let off = off.max().unwrap_or(0);
    assert!(
        off <= SMOOTH_SLACK,
        "{what}, ({x}, {y}): {shown:?} for {expected:?}"
    );
}
