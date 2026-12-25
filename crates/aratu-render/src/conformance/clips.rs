//! Layers whose clip has round corners, which look as if a round box ended where they do.

use std::time::{Duration, Instant};

use aratu_scene::{
    Atlas, Clip, Corners, LayerId, Placement, QuadStyle, Radii, Rect, Rgba, Scene, Track,
};

use super::corners::is_alike;
use super::glyphs::solid_glyph;
use super::pictures::{insert_image, whole};
use super::tracks::slow_track;
use super::{BLUE, GREEN, RED, Screenshot, TestBackend, WHITE};

const SIDE: u32 = 64;
const SCALE: f32 = 2.0;
const WHOLE: Rect = Rect::new(-10.0, -10.0, 60.0, 60.0);
const CARD: Rect = Rect::new(4.0, 6.0, 24.0, 20.0);
const RADIUS: f32 = 7.0;
const CORNER: (u32, u32) = (9, 13);
const CENTER: (u32, u32) = (32, 32);

// A layer over a blue one.
fn scene_with_a_layer() -> (Scene, LayerId) {
    let mut scene = Scene::new();
    let below = scene.push_layer();
    scene[below].quads.insert(WHOLE, QuadStyle::fill(BLUE));
    let layer = scene.push_layer();
    (scene, layer)
}

fn shown<S: TestBackend>(fill: impl FnOnce(&mut Scene, LayerId)) -> Option<Screenshot> {
    let mut stage = S::open(SIDE, SIDE, SCALE)?;
    let (mut scene, layer) = scene_with_a_layer();
    fill(&mut scene, layer);
    stage.sync(&mut scene);
    Some(stage.screenshot(WHITE))
}

fn expect_alike<S: TestBackend>(
    one: &Screenshot,
    other: &Screenshot,
    rows: std::ops::Range<u32>,
    what: &str,
) {
    for (x, y) in rows.flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
        let color = one.at(x, y);
        assert!(
            is_alike::<S>(color, (x, y), |x, y| other.at(x, y), SIDE),
            "{what}, ({x}, {y}): {color:?} for {:?}",
            other.at(x, y)
        );
    }
}

fn round_box(rect: Rect, radii: Radii) -> impl FnOnce(&mut Scene, LayerId) {
    let style = QuadStyle::fill(RED).with_radii(radii);
    move |scene, layer| {
        scene[layer].quads.insert(rect, style);
    }
}

fn cut_along(clip: Clip) -> impl FnOnce(&mut Scene, LayerId) {
    move |scene, layer| {
        scene[layer].quads.insert(WHOLE, QuadStyle::fill(RED));
        scene[layer].set_clip(Some(clip));
    }
}

pub fn a_round_clip_cuts_as_a_round_box_ends<S: TestBackend>() {
    let all = Radii::all(RADIUS);
    for radii in [
        all,
        all.only(Corners::TOP),
        all.only(Corners::TOP_LEFT | Corners::BOTTOM_RIGHT),
        Radii::each([4.0, 11.0, 7.5, 0.0]),
        Radii::each([20.0, 0.0, 0.0, 16.0]),
    ] {
        let clip = Clip::rounded(CARD, radii);
        let (Some(cut), Some(round)) = (
            shown::<S>(cut_along(clip)),
            shown::<S>(round_box(CARD, radii)),
        ) else {
            return;
        };
        expect_alike::<S>(&cut, &round, 0..SIDE, &format!("{radii:?}"));
    }
}

pub fn a_corner_in_part_out_of_sight_is_cut_where_it_was<S: TestBackend>() {
    let card = Clip::rounded(CARD, Radii::all(RADIUS));
    let view = Clip::from(Rect::new(0.0, 9.0, 32.0, 14.0));
    let (Some(cut), Some(round)) = (
        shown::<S>(cut_along(card.within(&view))),
        shown::<S>(round_box(CARD, Radii::all(RADIUS))),
    ) else {
        return;
    };
    expect_alike::<S>(&cut, &round, 18..46, "in sight");
    assert_eq!([cut.at(32, 16), cut.at(32, 47)], [BLUE; 2]);
}

pub fn a_round_clip_cuts_boxes_of_every_kind<S: TestBackend>() {
    let kinds = [
        QuadStyle::fill(RED),
        QuadStyle::fill(RED).border(3.0, GREEN),
        QuadStyle::gradient(RED, GREEN, 1.0),
        QuadStyle::shadow(RED, 3.0),
    ];
    for style in kinds {
        let clip = Clip::rounded(CARD, Radii::all(RADIUS));
        let shot = shown::<S>(|scene, layer| {
            scene[layer].quads.insert(CARD, style);
            scene[layer].set_clip(Some(clip));
        });
        let Some(shot) = shot else {
            return;
        };
        assert_eq!(shot.at(CORNER.0, CORNER.1), BLUE, "{style:?}");
        assert_ne!(shot.at(CENTER.0, CENTER.1), BLUE, "{style:?}");
    }
}

pub fn what_is_cut_and_fades_shows_what_is_below<S: TestBackend>() {
    let clip = Clip::rounded(CARD, Radii::all(RADIUS));
    let shot = shown::<S>(|scene, layer| {
        scene[layer].quads.insert(WHOLE, QuadStyle::fill(GREEN));
        scene[layer].set_clip(Some(clip));
        scene[layer].set_opacity(0.5);
    });
    let Some(shot) = shot else {
        return;
    };
    assert_eq!(shot.at(CORNER.0, CORNER.1), BLUE);
    let Rgba([_, green, blue, _]) = shot.at(CENTER.0, CENTER.1);
    assert!(green.abs_diff(128) < 3 && blue.abs_diff(128) < 3);
}

pub fn corners_of_two_boxes_are_each_cut_as_its_own<S: TestBackend>() {
    let sheet = Clip::rounded(
        Rect::new(4.0, 6.0, 24.0, 40.0),
        Radii::all(10.0).only(Corners::TOP),
    );
    let card = Clip::rounded(Rect::new(4.0, 0.0, 24.0, 26.0), Radii::all(5.0));
    let Some(shot) = shown::<S>(cut_along(card.within(&sheet))) else {
        return;
    };
    for (left, y, color) in [(10, 14, BLUE), (16, 18, RED), (9, 50, BLUE), (12, 48, RED)] {
        for x in [left, SIDE - 1 - left] {
            assert_eq!(shot.at(x, y), color, "({x}, {y})");
        }
    }
}

pub fn a_round_clip_goes_along_the_track_of_its_layer<S: TestBackend>() {
    let placed = |x: f32| Placement {
        offset: [x, 0.0],
        clip: Some(Clip::rounded(
            CARD.at(CARD.x + x, CARD.y),
            Radii::all(RADIUS),
        )),
        ..Placement::default()
    };
    let Some(track) = slow_track(6, placed(-4.0), placed(36.0)) else {
        return;
    };
    let on_its_way = shown::<S>(|scene, layer| {
        scene[layer].quads.insert(WHOLE, QuadStyle::fill(RED));
        scene[layer].place(placed(-4.0));
        scene.play_track(layer, track);
    });
    let (Some(on_its_way), Some(there)) =
        (on_its_way, shown::<S>(round_box(CARD, Radii::all(RADIUS))))
    else {
        return;
    };
    expect_alike::<S>(&on_its_way, &there, 0..SIDE, "a tenth of the way");
}

pub fn corners_that_leave_along_a_track_are_cut_until_they_do<S: TestBackend>() {
    let view = Clip::from(Rect::new(0.0, 9.0, 32.0, 23.0));
    let placed = |y: f32| Placement {
        offset: [0.0, y],
        clip: Some(Clip::rounded(CARD.at(CARD.x, CARD.y + y), Radii::all(RADIUS)).within(&view)),
        ..Placement::default()
    };
    let there = |place: Placement| {
        shown::<S>(|scene, layer| {
            scene[layer].quads.insert(WHOLE, QuadStyle::fill(RED));
            scene[layer].place(place);
        })
    };
    for (first, step) in [(1.0, -1.0), (-8.0, 1.5), (12.0, -1.0)] {
        let places: Vec<Placement> = (0..10_u8)
            .map(|at| placed(first + step * f32::from(at)))
            .collect();
        let hour = Duration::from_hours(1);
        let Some(start) = Instant::now().checked_sub(hour / 3) else {
            return;
        };
        let on_its_way = shown::<S>(|scene, layer| {
            scene[layer].quads.insert(WHOLE, QuadStyle::fill(RED));
            scene.play_track(layer, Track::new(start, hour / 9, places.clone()));
        });
        let (Some(on_its_way), Some(there)) = (on_its_way, there(places[3])) else {
            return;
        };
        expect_alike::<S>(&on_its_way, &there, 0..SIDE, &format!("{first} by {step}"));
    }
}

pub fn a_round_clip_cuts_pictures<S: TestBackend>() {
    let clip = Clip::rounded(CARD, Radii::all(RADIUS));
    let shot = shown::<S>(|scene, layer| {
        let image = insert_image::<S>(scene, 255);
        scene[layer].pictures.insert(CARD, whole(image));
        scene[layer].set_clip(Some(clip));
    });
    let Some(shot) = shot else {
        return;
    };
    assert_eq!([shot.at(CORNER.0, CORNER.1), shot.at(20, 20)], [BLUE, RED]);
}

pub fn a_round_clip_cuts_glyphs<S: TestBackend>() {
    let clip = Clip::rounded(CARD, Radii::all(RADIUS));
    let shot = shown::<S>(|scene, layer| {
        scene.atlas = Atlas::new(32, 32);
        let glyph = solid_glyph(scene, 16, 16, 255, RED);
        let corner = Rect::new(CARD.x, CARD.y, 8.0, 8.0);
        scene[layer].glyphs.insert(corner, glyph);
        scene[layer].set_clip(Some(clip));
    });
    let Some(shot) = shot else {
        return;
    };
    assert_eq!([shot.at(CORNER.0, CORNER.1), shot.at(20, 24)], [BLUE, RED]);
}

pub fn a_hole_is_cut_along_a_round_clip<S: TestBackend>() {
    let Some(mut stage) = S::open(SIDE, SIDE, SCALE) else {
        return;
    };
    let (mut scene, layer) = scene_with_a_layer();
    let place = scene[layer].quads.insert(CARD, QuadStyle::default());
    scene[layer].set_native_view(Some((3, place)));
    scene[layer].set_clip(Some(Clip::rounded(CARD, Radii::all(RADIUS))));
    stage.sync(&mut scene);
    stage.set_hole(3, true);
    let shot = stage.screenshot(WHITE);
    let clear = Rgba::TRANSPARENT;
    assert_eq!(shot.at(CORNER.0, CORNER.1), BLUE);
    assert_eq!(shot.at(CENTER.0, CENTER.1), clear);
}
