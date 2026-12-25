//! Layers that are seen as much as the shape of a mask is opaque.

use std::time::Instant;

use aratu_scene::{
    Atlas, LayerId, MaskPart, Masking, Placement, QuadStyle, Rect, Rgba, Scene, Track,
};

use super::glyphs::solid_glyph;
use super::pictures::{insert_image, whole};
use super::tracks::{at, slow_track};
use super::{BLUE, GREEN, RED, Screenshot, TestBackend, WHITE, expect_near};

const SIDE: u32 = 64;
const WHOLE: Rect = Rect::new(0.0, 0.0, 64.0, 64.0);
const LEFT: Rect = Rect::new(0.0, 0.0, 32.0, 64.0);
const TOP: Rect = Rect::new(0.0, 0.0, 64.0, 32.0);

struct Mask {
    shape: LayerId,
    content: LayerId,
}

fn part(base: LayerId, is_shape: bool) -> MaskPart {
    MaskPart { base, is_shape }
}

fn put_in(scene: &mut Scene, layer: LayerId, within: MaskPart) {
    let masking = Masking {
        within: Some(within),
        ..scene.masking(layer)
    };
    scene.set_masking(layer, masking);
    scene[layer].set_clip(Some(WHOLE.into()));
}

fn add_mask(scene: &mut Scene, around: Option<MaskPart>) -> Mask {
    let [shape, content] = [scene.push_layer(), scene.push_layer()];
    let masking = Masking {
        within: None,
        around,
    };
    scene.set_masking(shape, masking);
    put_in(scene, shape, part(shape, true));
    put_in(scene, content, part(shape, false));
    Mask { shape, content }
}

fn fill(scene: &mut Scene, layer: LayerId, rect: Rect, color: Rgba) {
    scene[layer].quads.insert(rect, QuadStyle::fill(color));
}

// Something red that is seen through a mask, over a blue ground.
fn scene_with_a_mask() -> (Scene, Mask) {
    let mut scene = Scene::new();
    let below = scene.push_layer();
    fill(&mut scene, below, WHOLE, BLUE);
    let mask = add_mask(&mut scene, None);
    fill(&mut scene, mask.content, WHOLE, RED);
    (scene, mask)
}

fn shown<S: TestBackend>(scene: &mut Scene) -> Option<Screenshot> {
    let mut stage = S::open(SIDE, SIDE, 1.0)?;
    stage.sync(scene);
    Some(stage.screenshot(WHITE))
}

fn mix(from: Rgba, to: Rgba, alpha: u8) -> Rgba {
    let mixed = |at: usize| {
        let [from, to] = [from, to].map(|color| u32::from(color.0[at]));
        (from * (255 - u32::from(alpha)) + to * u32::from(alpha)).div_ceil(255) as u8
    };
    Rgba([0, 1, 2, 3].map(mixed))
}

pub fn what_a_shape_leaves_clear_is_not_seen<S: TestBackend>() {
    for color in [Rgba::BLACK, WHITE, GREEN] {
        let (mut scene, mask) = scene_with_a_mask();
        fill(&mut scene, mask.shape, LEFT, color);
        let Some(shot) = shown::<S>(&mut scene) else {
            return;
        };
        assert_eq!([shot.at(31, 9), shot.at(32, 9)], [RED, BLUE], "{color:?}");
    }
}

pub fn what_is_in_a_mask_shows_as_much_as_its_shape_is_opaque<S: TestBackend>() {
    let (mut scene, mask) = scene_with_a_mask();
    let alphas = [0, 40, 128, 230];
    for (at, alpha) in (0..).zip(alphas) {
        let row = Rect::new(0.0, 16.0 * at as f32, 64.0, 16.0);
        fill(&mut scene, mask.shape, row, Rgba::new(0, 0, 0, alpha));
    }
    let Some(shot) = shown::<S>(&mut scene) else {
        return;
    };
    for (row, alpha) in (0..).zip(alphas) {
        let expected = mix(BLUE, RED, alpha);
        expect_near(&shot, (20, 16 * row + 8), expected, &format!("{alpha}"));
    }
}

pub fn a_shape_may_be_opaque_in_the_middle_and_clear_around<S: TestBackend>() {
    for (from, first) in [(8.0, RED), (8.5, mix(BLUE, RED, 191))] {
        let (mut scene, mask) = scene_with_a_mask();
        let over = scene.push_layer();
        put_in(&mut scene, over, part(mask.shape, false));
        fill(&mut scene, over, Rect::new(30.0, 0.0, 4.0, 64.0), GREEN);
        fill(&mut scene, mask.shape, WHOLE, Rgba::new(0, 0, 0, 128));
        let middle = Rect::new(from, 16.0, 56.0 - from, 32.0);
        fill(&mut scene, mask.shape, middle, Rgba::BLACK);
        let Some(shot) = shown::<S>(&mut scene) else {
            return;
        };
        let (soft_red, soft_green) = (mix(BLUE, RED, 128), mix(BLUE, GREEN, 128));
        let expected = [
            ((7, 30), soft_red),
            ((8, 30), first),
            ((9, 30), RED),
            ((55, 30), RED),
            ((56, 30), soft_red),
            ((20, 15), soft_red),
            ((20, 16), RED),
            ((20, 47), RED),
            ((20, 48), soft_red),
            ((31, 5), soft_green),
            ((31, 30), GREEN),
            ((31, 60), soft_green),
        ];
        for (at, color) in expected {
            expect_near(&shot, at, color, &format!("{at:?} from {from}"));
        }
    }
}

pub fn what_is_covered_in_a_mask_does_not_show_through<S: TestBackend>() {
    let (mut scene, mask) = scene_with_a_mask();
    let over = scene.push_layer();
    put_in(&mut scene, over, part(mask.shape, false));
    fill(&mut scene, over, LEFT, GREEN);
    fill(&mut scene, mask.shape, WHOLE, Rgba::new(0, 0, 0, 100));
    let Some(shot) = shown::<S>(&mut scene) else {
        return;
    };
    expect_near(&shot, (10, 10), mix(BLUE, GREEN, 100), "not the red");
    expect_near(&shot, (50, 10), mix(BLUE, RED, 100), "nothing covers it");
}

pub fn a_mask_whose_shape_is_empty_shows_nothing<S: TestBackend>() {
    let (mut scene, _) = scene_with_a_mask();
    let over = scene.push_layer();
    fill(&mut scene, over, Rect::new(0.0, 0.0, 8.0, 8.0), GREEN);
    let Some(shot) = shown::<S>(&mut scene) else {
        return;
    };
    assert_eq!([shot.at(4, 4), shot.at(20, 20)], [GREEN, BLUE]);
}

pub fn a_shape_fades_along_a_gradient<S: TestBackend>() {
    let (mut scene, mask) = scene_with_a_mask();
    let fading = QuadStyle::gradient(Rgba::BLACK, Rgba::new(0, 0, 0, 0), 0.0);
    scene[mask.shape].quads.insert(WHOLE, fading);
    let Some(shot) = shown::<S>(&mut scene) else {
        return;
    };
    for y in [2, 16, 32, 48, 61] {
        let alpha = ((y as f32 + 0.5) / 64.0 * 255.0) as u8;
        expect_near(&shot, (30, y), mix(BLUE, RED, alpha), "from top to bottom");
    }
}

pub fn a_shape_that_fades_takes_all_along_at_once<S: TestBackend>() {
    let (mut scene, mask) = scene_with_a_mask();
    fill(&mut scene, mask.shape, WHOLE, Rgba::BLACK);
    let over = scene.push_layer();
    put_in(&mut scene, over, part(mask.shape, false));
    fill(&mut scene, over, LEFT, GREEN);
    let Some(mut stage) = S::open(SIDE, SIDE, 1.0) else {
        return;
    };
    for opacity in [1.0, 0.5, 0.0] {
        scene[mask.shape].set_opacity(opacity);
        stage.sync(&mut scene);
        let shot = stage.screenshot(WHITE);
        let expected = mix(BLUE, GREEN, (opacity * 255.0) as u8);
        expect_near(&shot, (10, 10), expected, &format!("{opacity}"));
    }
}

pub fn a_shape_and_its_content_move_apart<S: TestBackend>() {
    let Some(mut stage) = S::open(SIDE, SIDE, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let below = scene.push_layer();
    fill(&mut scene, below, WHOLE, BLUE);
    let mask = add_mask(&mut scene, None);
    fill(&mut scene, mask.content, LEFT, RED);
    fill(&mut scene, mask.content, LEFT.at(32.0, 0.0), GREEN);
    let small = Rect::new(0.0, 0.0, 16.0, 16.0);
    fill(&mut scene, mask.shape, small, Rgba::BLACK);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!([shot.at(8, 8), shot.at(40, 8)], [RED, BLUE]);

    scene[mask.shape].set_offset([32.0, 0.0]);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!([shot.at(8, 8), shot.at(40, 8)], [BLUE, GREEN]);

    scene[mask.content].set_offset([32.0, 0.0]);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!([shot.at(8, 8), shot.at(40, 8)], [BLUE, RED]);
}

pub fn a_mask_in_another_shows_what_both_do<S: TestBackend>() {
    for is_shape in [false, true] {
        let mut scene = Scene::new();
        let below = scene.push_layer();
        fill(&mut scene, below, WHOLE, BLUE);
        let outer = add_mask(&mut scene, None);
        let (side, other) = if is_shape {
            (outer.content, outer.shape)
        } else {
            (outer.shape, outer.content)
        };
        let inner = add_mask(&mut scene, Some(part(outer.shape, is_shape)));
        fill(&mut scene, side, LEFT, if is_shape { RED } else { GREEN });
        fill(&mut scene, inner.shape, TOP, GREEN);
        fill(&mut scene, inner.content, WHOLE, RED);
        assert!(scene[other].quads.is_empty(), "all is in the inner one");
        let Some(shot) = shown::<S>(&mut scene) else {
            return;
        };
        let corners = [(9, 9), (54, 9), (9, 54), (54, 54)].map(|(x, y)| shot.at(x, y));
        assert_eq!(corners, [RED, BLUE, BLUE, BLUE], "in the shape: {is_shape}");
    }
}

pub fn a_mask_is_drawn_between_what_is_under_and_over_it<S: TestBackend>() {
    let (mut scene, mask) = scene_with_a_mask();
    fill(&mut scene, mask.shape, LEFT, Rgba::new(0, 0, 0, 128));
    let over = scene.push_layer();
    fill(&mut scene, over, TOP, Rgba::new(0, 255, 0, 128));
    let Some(shot) = shown::<S>(&mut scene) else {
        return;
    };
    let masked = mix(BLUE, RED, 128);
    expect_near(&shot, (9, 50), masked, "alone");
    expect_near(&shot, (9, 9), mix(masked, GREEN, 128), "under the green");
    expect_near(&shot, (50, 9), mix(BLUE, GREEN, 128), "past the shape");
}

pub fn what_leaves_a_mask_is_seen_whole<S: TestBackend>() {
    let Some(mut stage) = S::open(SIDE, SIDE, 1.0) else {
        return;
    };
    let (mut scene, mask) = scene_with_a_mask();
    fill(&mut scene, mask.shape, LEFT, Rgba::BLACK);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(50, 9), BLUE);

    scene.set_masking(mask.content, Masking::default());
    scene.remove_layer(mask.shape);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(50, 9), RED);
}

pub fn a_mask_goes_along_the_tracks_of_its_layers<S: TestBackend>() {
    let Some(mut stage) = S::open(SIDE, SIDE, 1.0) else {
        return;
    };
    let within = |x: f32| Placement {
        clip: Some(Rect::new(x, 0.0, 20.0, 64.0).into()),
        ..at(x)
    };
    let track = || slow_track(30, within(0.0), within(40.0));
    let (Some(first), Some(second)) = (track(), track()) else {
        return;
    };
    let (mut scene, mask) = scene_with_a_mask();
    let half = Rect::new(0.0, 0.0, 10.0, 64.0);
    fill(&mut scene, mask.shape, half, Rgba::BLACK);
    scene.play_track(mask.shape, first);
    scene.play_track(mask.content, second);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    let seen = [10, 25, 35].map(|x| shot.at(x, 30));
    assert_eq!(seen, [BLUE, RED, BLUE], "half of the way, from 20 to 30");

    let places = [within(0.0), within(40.0)];
    let now = Instant::now();
    for layer in [mask.shape, mask.content] {
        let ended = now.checked_sub(std::time::Duration::from_secs(9));
        let ended = ended.map(|start| Track::new(start, std::time::Duration::from_secs(1), places));
        if let Some(track) = ended {
            scene.play_track(layer, track);
        }
    }
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!([shot.at(25, 30), shot.at(45, 30)], [BLUE, RED]);
}

pub fn what_is_behind_letters_shows_through_them<S: TestBackend>() {
    let (mut scene, mask) = scene_with_a_mask();
    scene.atlas = Atlas::new(32, 32);
    for (x, coverage) in [(4.0, 255), (24.0, 90)] {
        let letter = solid_glyph(&mut scene, 12, 12, coverage, Rgba::BLACK);
        let rect = Rect::new(x, 4.0, 12.0, 12.0);
        scene[mask.shape].glyphs.insert(rect, letter);
    }
    let Some(shot) = shown::<S>(&mut scene) else {
        return;
    };
    assert_eq!([shot.at(10, 10), shot.at(20, 10)], [RED, BLUE]);
    expect_near(&shot, (30, 10), mix(BLUE, RED, 90), "a letter in gray");
}

pub fn a_picture_shows_through_another<S: TestBackend>() {
    let mut scene = Scene::new();
    let below = scene.push_layer();
    fill(&mut scene, below, WHOLE, BLUE);
    let mask = add_mask(&mut scene, None);
    let [seen, shape] = [255, 128].map(|alpha| insert_image::<S>(&mut scene, alpha));
    let half = Rect::new(0.0, 0.0, 32.0, 64.0);
    scene[mask.content].pictures.insert(WHOLE, whole(seen));
    scene[mask.shape].pictures.insert(half, whole(shape));
    let Some(shot) = shown::<S>(&mut scene) else {
        return;
    };
    expect_near(&shot, (10, 10), mix(BLUE, RED, 128), "its first quarter");
    expect_near(&shot, (10, 54), BLUE, "blue over blue");
    expect_near(&shot, (50, 10), BLUE, "past the shape");
}
