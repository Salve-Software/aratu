//! Layers that go somewhere by themselves, and grow as they do.

use std::time::{Duration, Instant};

use aratu_scene::{Placement, QuadStyle, Rect, Rgba, Scene, Track};

use super::{BLUE, COMPOSITOR_SLACK, GREEN, RED, Stage, WHITE, expect_near};

/// A track of two places, `gone` minutes into the hour it takes; steps so long stand still in a test.
fn halfway(gone: u64, from: Placement, to: Placement) -> Option<Track> {
    let start = Instant::now().checked_sub(Duration::from_secs(60 * gone))?;
    Some(Track::new(start, Duration::from_secs(3600), vec![from, to]))
}

pub(super) fn at(x: f32) -> Placement {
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

    scene.play_track(layer, track);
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

    scene.play_track(layer, track);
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
    scene.play_track(layer, track);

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
    scene.play_track(layer, track);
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
    scene.play_track(layer, track);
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
