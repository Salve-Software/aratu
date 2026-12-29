use aratu_scene::{
    Atlas, Corners, Gradient, Image, ImageId, ImageStyle, Placement, QuadStyle, Radii, Rect, Rgba,
    Scene, TexelRegion, Transform,
};

use super::glyphs::solid_glyph;
use super::tracks::slow_track;
use super::{
    BLUE, GREEN, RECT_BYTES, RED, STYLE_BYTES, TestBackend, WHITE, expect_bytes, expect_draw_calls,
    expect_near, expect_upload,
};
use crate::SyncStats;

pub(super) fn quadrant_image(alpha: u8) -> Image {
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
    Image::new(8, 8, pixels).expect("8 x 8 texels")
}

pub(super) fn insert_image<S: TestBackend>(scene: &mut Scene, alpha: u8) -> ImageId {
    scene.images.insert(S::place(quadrant_image(alpha)))
}

pub(super) fn whole(image: ImageId) -> ImageStyle {
    ImageStyle::new(image.slot(), [0, 0, 8, 8])
}

pub fn a_picture_shows_its_image_across_its_rect<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 80, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let layer = scene.push_layer();
    scene[layer]
        .pictures
        .insert(Rect::new(8.0, 8.0, 32.0, 32.0), whole(image));

    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);

    expect_draw_calls::<S>(&shot, 1);
    assert_eq!(shot.at(12, 12), RED, "top left");
    assert_eq!(shot.at(35, 12), GREEN, "top right");
    assert_eq!(shot.at(12, 35), BLUE, "bottom left");
    assert_eq!(shot.at(35, 35), WHITE, "bottom right");
    assert_eq!(shot.at(4, 4), Rgba::BLACK, "outside");
    assert_eq!(shot.at(42, 20), Rgba::BLACK, "past the right edge");
}

pub fn a_picture_shows_only_its_source<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let layer = scene.push_layer();
    let green = ImageStyle::new(image.slot(), [4, 0, 4, 4]);
    scene[layer]
        .pictures
        .insert(Rect::new(0.0, 0.0, 32.0, 32.0), green);

    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);

    for (x, y) in [(1, 1), (30, 1), (1, 30), (30, 30), (16, 16)] {
        assert_eq!(shot.at(x, y), GREEN, "({x}, {y})");
    }
}

pub fn pictures_side_by_side_leave_nothing_between_them<S: TestBackend>() {
    let Some(mut stage) = S::open(96, 96, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let red = [255, 0, 0, 255].repeat(64);
    let image = Image::new(8, 8, red).expect("8 x 8 texels");
    let image = scene.images.insert(S::place(image));
    let layer = scene.push_layer();
    for (across, down) in (-4..8).flat_map(|down| (-4..8).map(move |across| (across, down))) {
        let [x, y] = [across, down].map(|tiles| tiles as f32 * 24.0);
        let tile = Rect::new(x, y, 24.0, 24.0);
        scene[layer].pictures.insert(tile, whole(image));
    }
    for (by, turn) in [
        (1.3, 0.0),
        (0.77, 0.0),
        (1.19, 0.31),
        (0.83, 1.1),
        (2.6, 0.02),
    ] {
        scene[layer].set_transform(Transform::around([48.3, 47.1], by, turn));
        stage.sync(&mut scene);
        let shot = stage.screenshot(Rgba::BLACK);
        for (x, y) in (0..96).flat_map(|y| (0..96).map(move |x| (x, y))) {
            assert_eq!(shot.at(x, y), RED, "({x}, {y}), {by} times, by {turn}");
        }
    }
}

pub fn a_rounded_picture_leaves_its_corners_clear<S: TestBackend>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let layer = scene.push_layer();
    let rounded = whole(image).radius(16.0);
    scene[layer]
        .pictures
        .insert(Rect::new(8.0, 8.0, 32.0, 32.0), rounded);

    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);

    assert_eq!(shot.at(9, 9), Rgba::BLACK, "outside the circle");
    assert_eq!(shot.at(38, 38), Rgba::BLACK, "outside the circle");
    assert_eq!(shot.at(14, 18), RED, "inside it");
    assert_eq!(shot.at(33, 33), WHITE, "inside it");
}

pub fn a_picture_scaled_by_axis_has_the_corners_of_one_of_its_size<S: TestBackend>() {
    let drawn = |width: f32, by: f32| {
        let mut stage = S::open(48, 48, 1.0)?;
        let mut scene = Scene::new();
        let image = insert_image::<S>(&mut scene, 255);
        let layer = scene.push_layer();
        let rect = Rect::new(24.0 - width / 2.0, 8.0, width, 32.0);
        let round = whole(image).radius(4.0);
        scene[layer].pictures.insert(rect, round);
        let wider = Transform::around_axes([24.0, 24.0], [by, 1.0], 0.0);
        scene[layer].set_transform(wider);
        stage.sync(&mut scene);
        Some(stage.screenshot(Rgba::BLACK))
    };
    let Some((scaled, even)) = drawn(10.0, 4.0).zip(drawn(40.0, 1.0)) else {
        return;
    };
    for (x, y) in (0..48).flat_map(|y| (0..48).map(move |x| (x, y))) {
        expect_near(&scaled, (x, y), even.at(x, y), "scaled across");
    }
}

pub fn only_the_corners_asked_for_of_a_picture_are_round<S: TestBackend>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let layer = scene.push_layer();
    let top = whole(image).with_radii(Radii::all(12.0).only(Corners::TOP));
    scene[layer]
        .pictures
        .insert(Rect::new(8.0, 8.0, 32.0, 32.0), top);

    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);

    assert_eq!(shot.at(9, 9), Rgba::BLACK, "top left");
    assert_eq!(shot.at(38, 9), Rgba::BLACK, "top right");
    assert_eq!(shot.at(9, 38), BLUE, "bottom left");
    assert_eq!(shot.at(38, 38), WHITE, "bottom right");
}

pub fn a_box_that_shows_an_image_looks_as_a_picture_of_it<S: TestBackend>() {
    let shown = |in_a_box: bool, radius: f32| {
        let mut stage = S::open(80, 80, 2.0)?;
        let mut scene = Scene::new();
        let image = insert_image::<S>(&mut scene, 200);
        let style = scene.images.show_in_quads(image);
        let layer = scene.push_layer();
        let (rect, place) = (Rect::new(6.0, 4.0, 22.0, 30.0), &mut scene[layer]);
        if in_a_box {
            place.quads.insert(rect, style.radius(radius));
        } else {
            place.pictures.insert(rect, whole(image).radius(radius));
        }
        place.set_offset([3.0, 5.0]);
        place.set_stretch([9.0, 0.0]);
        place.set_opacity(0.8);
        stage.sync(&mut scene);
        Some(stage.screenshot(Rgba::BLACK))
    };
    for radius in [0.0, 8.0] {
        let (Some(picture), Some(image)) = (shown(false, radius), shown(true, radius)) else {
            return;
        };
        for (x, y) in (0..80).flat_map(|y| (0..80).map(move |x| (x, y))) {
            let (Rgba(one), Rgba(other)) = (picture.at(x, y), image.at(x, y));
            let mut channels = one.iter().zip(other);
            let is_same = channels.all(|(one, other)| one.abs_diff(other) <= 1);
            assert!(is_same, "({x}, {y}): {one:?} and {other:?}");
        }
    }
}

pub fn a_box_that_shows_an_image_is_painted_in_the_order_of_the_boxes<S: TestBackend>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let [first, second] = [(); 2].map(|()| {
        let image = insert_image::<S>(&mut scene, 255);
        scene.images.show_in_quads(image)
    });
    let fading = Gradient::new([BLUE, BLUE, BLUE]);
    let fading = scene.gradient_style(&fading);
    let layer = scene.push_layer();
    let boxes = &mut scene[layer].quads;
    let at = |side: f32| Rect::new(side, side, 32.0, 32.0);
    boxes.insert(at(0.0), QuadStyle::fill(BLUE));
    let changing = boxes.insert(at(4.0), first);
    boxes.insert(Rect::new(20.0, 4.0, 12.0, 12.0), fading);
    boxes.insert(at(16.0), second);
    boxes.insert(Rect::new(30.0, 30.0, 4.0, 4.0), QuadStyle::fill(GREEN));
    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);
    expect_draw_calls::<S>(&shot, 5);
    let shown = [(1, 1), (8, 8), (24, 8), (22, 22), (42, 22), (32, 32)];
    for (at, (color, expected)) in shown
        .into_iter()
        .zip([BLUE, RED, BLUE, RED, GREEN, GREEN])
        .enumerate()
    {
        expect_near(&shot, color, expected, &format!("place {at}"));
    }

    scene[layer]
        .quads
        .set_style(changing, QuadStyle::fill(WHITE));
    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);
    assert_eq!([shot.at(8, 8), shot.at(22, 22)], [WHITE, RED]);
}

pub fn pictures_paint_above_quads_and_under_glyphs<S: TestBackend>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    scene.atlas = Atlas::new(16, 16);
    let image = insert_image::<S>(&mut scene, 255);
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
    let shot = stage.screenshot(WHITE);

    expect_draw_calls::<S>(&shot, 3);
    assert_eq!(shot.at(11, 11), BLUE, "the glyph on top");
    assert_eq!(shot.at(6, 6), RED, "the picture over the quad");
    assert_eq!(shot.at(30, 30), GREEN, "the quad");
    assert_eq!(shot.at(44, 44), WHITE);
}

pub fn a_translucent_image_blends_with_what_is_below<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 128);
    let layer = scene.push_layer();
    scene[layer]
        .pictures
        .insert(Rect::new(0.0, 0.0, 32.0, 32.0), whole(image));

    stage.sync(&mut scene);
    let Rgba([r, g, b, a]) = stage.screenshot(WHITE).at(4, 4);

    assert_eq!((r, a), (255, 255), "red over white");
    assert!(
        (126..=128).contains(&g) && g == b,
        "half of the white shows: ({g}, {b})"
    );
}

pub fn an_image_is_uploaded_once_and_a_move_is_one_rect<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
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
    let shot = stage.screenshot(Rgba::BLACK);
    assert_eq!(shot.at(2, 2), Rgba::BLACK, "where it was");
    assert_eq!(shot.at(42, 42), RED, "where it is");
    assert_eq!(shot.at(22, 2), RED, "the other one");
}

pub fn a_picture_of_a_removed_image_draws_nothing<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let layer = scene.push_layer();
    scene[layer]
        .pictures
        .insert(Rect::new(0.0, 0.0, 32.0, 32.0), whole(image));
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(Rgba::BLACK).at(4, 4), RED);

    scene.images.remove(image);
    let replaced = insert_image::<S>(&mut scene, 255);
    assert_eq!(replaced.slot(), image.slot(), "the slot is given out again");
    scene.images.remove(replaced);
    stage.sync(&mut scene);

    assert_eq!(stage.screenshot(Rgba::BLACK).at(4, 4), Rgba::BLACK);
}

pub fn an_image_that_changes_in_part_is_sent_in_part<S: TestBackend>() {
    change_in_part::<S>(quadrant_image(255));
}

pub fn an_image_where_the_backend_keeps_it_changes_in_part<S: TestBackend>() {
    change_in_part::<S>(S::place(quadrant_image(255)));
}

fn change_in_part<S: TestBackend>(image: Image) {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let is_shared = image.shared_pixels().is_some();
    let mut scene = Scene::new();
    let image = scene.images.insert(image);
    let layer = scene.push_layer();
    let rect = Rect::new(8.0, 8.0, 32.0, 32.0);
    scene[layer].pictures.insert(rect, whole(image));
    stage.sync(&mut scene);
    let before = stage.screenshot(Rgba::BLACK);

    for color in [BLUE, WHITE, BLUE, WHITE, BLUE] {
        let right = TexelRegion::from([5, 0, 3, 4]);
        let row = [color.0; 3];
        assert!(scene.images.update(image, right, [row.as_flattened(); 4]));
        assert!(scene.is_dirty());
        let sent = stage.sync(&mut scene);
        let bytes = if is_shared { 0 } else { 3 * 4 * 4 };
        expect_bytes::<S>(sent, bytes, "the texels that changed");
        let shot = stage.screenshot(Rgba::BLACK);
        assert_eq!(shot.at(32, 12), color, "what changed");
        for (x, y) in (0..48).flat_map(|y| (0..48).map(move |x| (x, y))) {
            if !(26..41).contains(&x) || !(8..26).contains(&y) {
                assert_eq!(shot.at(x, y), before.at(x, y), "({x}, {y})");
            }
        }
    }
}

pub fn a_removed_picture_gets_no_size_from_the_stretch_of_its_layer<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let layer = scene.push_layer();
    let rect = Rect::new(20.0, 20.0, 8.0, 8.0);
    let gone = scene[layer].pictures.insert(rect, whole(image));
    scene[layer].pictures.insert(rect, whole(image));
    scene[layer].pictures.remove(gone);
    scene[layer].set_stretch([4.0, 4.0]);
    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);
    assert_eq!(shot.at(1, 1), Rgba::BLACK, "where a free slot is");
    assert_eq!(shot.at(30, 30), WHITE, "the other is larger");
}

pub fn a_layer_fades_and_clips_its_pictures<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let layer = scene.push_layer();
    scene[layer]
        .pictures
        .insert(Rect::new(0.0, 0.0, 64.0, 64.0), whole(image));
    scene[layer].set_opacity(0.5);
    scene[layer].set_clip(Some(Rect::new(0.0, 0.0, 16.0, 64.0).into()));

    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);

    let Rgba([r, g, b, _]) = shot.at(4, 4);
    assert!(
        r == 255 && (126..=129).contains(&g) && g == b,
        "half red over white: ({r}, {g}, {b})"
    );
    assert_eq!(shot.at(40, 4), WHITE, "clipped");
}

pub fn a_removed_layer_takes_its_pictures_along<S: TestBackend>() {
    let Some(mut stage) = S::open(48, 48, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let layer = scene.push_layer();
    let square = Rect::new(8.0, 8.0, 32.0, 32.0);
    scene[layer].pictures.insert(square, whole(image));
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(12, 12), RED);

    scene.remove_layer(layer);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(12, 12), WHITE);
}

pub fn a_picture_is_cut_anew_where_its_layer_changes_its_shape<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let square = Rect::new(0.0, 0.0, 16.0, 16.0);
    for (y, style) in [
        (0.0, whole(image).keeps_proportions()),
        (20.0, whole(image)),
    ] {
        let layer = scene.push_layer();
        scene[layer].pictures.insert(square, style);
        scene[layer].set_offset([0.0, y]);
        scene[layer].set_stretch([32.0, 0.0]);
    }
    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);

    let across = |y: u32| [shot.at(6, y), shot.at(41, y)];
    assert_eq!([across(0), across(15)], [[RED, GREEN], [BLUE, WHITE]]);
    assert_eq!([across(26), across(30)], [[RED, GREEN], [BLUE, WHITE]]);
    let is_blended = |y: u32| ![RED, BLUE].contains(&shot.at(6, y));
    assert!(is_blended(8), "a texel is as tall as it is wide");
    assert!(!is_blended(26), "without it, the image is distorted");
}

pub fn a_picture_is_cut_along_the_track_of_its_layer<S: TestBackend>() {
    let stretched = |by: f32| Placement {
        stretch: [by, 0.0],
        ..Placement::default()
    };
    let way = slow_track(6, stretched(48.0), stretched(0.0));
    let (Some(mut stage), Some(track)) = (S::open(64, 24, 1.0), way) else {
        return;
    };
    let mut scene = Scene::new();
    let image = insert_image::<S>(&mut scene, 255);
    let layer = scene.push_layer();
    let square = Rect::new(0.0, 0.0, 16.0, 16.0);
    let style = whole(image).keeps_proportions();
    scene[layer].pictures.insert(square, style);
    scene.play_track(layer, track);
    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);
    assert_eq!(shot.at(4, 0), RED);
    assert_eq!(shot.at(54, 15), WHITE, "nearly as wide as it began");
    let is_blended = ![RED, BLUE].contains(&shot.at(4, 9));
    assert!(is_blended, "a texel is as tall as it is wide");

    scene[layer].place(Placement::default());
    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);
    assert_eq!([shot.at(4, 5), shot.at(4, 10)], [RED, BLUE], "whole again");
    assert_eq!(shot.at(20, 5), Rgba::BLACK);
}
