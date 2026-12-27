use std::time::{Duration, Instant};

use aratu_scene::{Atlas, GlyphStyle, Placement, QuadStyle, Rect, Rgba, Scene, Track};

use super::{BLUE, COMPOSITOR_SLACK, GREEN, RED, TestBackend, WHITE, expect_near};

pub(super) fn slow_track(gone: u64, from: Placement, to: Placement) -> Option<Track> {
    let start = Instant::now().checked_sub(Duration::from_secs(60 * gone))?;
    Some(Track::new(start, Duration::from_hours(1), vec![from, to]))
}

pub(super) fn at(x: f32) -> Placement {
    Placement {
        offset: [x, 0.0],
        ..Placement::default()
    }
}

pub fn a_layer_on_a_track_is_drawn_on_its_way<S: TestBackend>() {
    let (Some(mut stage), Some(track)) = (S::open(80, 16, 1.0), slow_track(6, at(0.0), at(100.0)))
    else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let square = Rect::new(0.0, 0.0, 20.0, 16.0);
    scene[layer].quads.insert(square, QuadStyle::fill(BLUE));
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(2, 8), BLUE);

    scene.play_track(layer, track);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);

    assert_eq!(shot.at(20, 8), BLUE, "a tenth of the way, from 10 to 30");
    assert_eq!(shot.at(7, 8), WHITE, "where it was");
    assert_eq!(shot.at(33, 8), WHITE);
    let hit = scene.hit_test(20.0, 8.0);
    assert_eq!(hit.map(|hit| hit.layer), Some(layer), "touched where it is");
    assert!(scene.hit_test(2.0, 8.0).is_none());
}

pub fn a_clip_goes_along_the_track_of_its_layer<S: TestBackend>() {
    let clipped = |x: f32| Placement {
        clip: Some(Rect::new(x, 0.0, 10.0, 16.0).into()),
        ..at(x)
    };
    let (Some(mut stage), Some(track)) = (
        S::open(80, 16, 1.0),
        slow_track(6, clipped(0.0), clipped(100.0)),
    ) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let square = Rect::new(0.0, 0.0, 40.0, 16.0);
    scene[layer].quads.insert(square, QuadStyle::fill(BLUE));
    scene[layer].place(clipped(0.0));
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(12, 8), WHITE, "cut at ten");

    scene.play_track(layer, track);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);

    assert_eq!(shot.at(15, 8), BLUE, "ten wide, from 10 to 20");
    assert_eq!(shot.at(7, 8), WHITE);
    assert_eq!(shot.at(24, 8), WHITE, "still cut");
}

pub fn a_box_that_moves_or_comes_goes_along_the_track<S: TestBackend>() {
    let growing = |x: f32| Placement {
        stretch: [x, 0.0],
        ..at(x)
    };
    let way = slow_track(6, growing(0.0), growing(100.0));
    let (Some(mut stage), Some(track)) = (S::open(160, 16, 1.0), way) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let square = Rect::new(0.0, 0.0, 20.0, 16.0);
    let first = scene[layer].quads.insert(square, QuadStyle::fill(BLUE));
    scene.play_track(layer, track);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(
        [7, 13, 37, 43].map(|x| shot.at(x, 8)),
        [WHITE, BLUE, BLUE, WHITE]
    );

    scene[layer].quads.set_position(first, 40.0, 0.0);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    let there = [47, 53, 77, 83].map(|x| shot.at(x, 8));
    assert_eq!(there, [WHITE, BLUE, BLUE, WHITE], "40 further");

    let second = Rect::new(90.0, 0.0, 10.0, 16.0);
    (scene[layer].quads).insert(second, QuadStyle::fill(GREEN));
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    let there = [47, 53, 77, 83, 103, 117, 123].map(|x| shot.at(x, 8));
    assert_eq!(there, [WHITE, BLUE, BLUE, WHITE, GREEN, GREEN, WHITE]);

    scene[layer].place(Placement::default());
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    let there = [37, 43, 57, 63, 93, 97, 103].map(|x| shot.at(x, 8));
    assert_eq!(
        there,
        [WHITE, BLUE, BLUE, WHITE, GREEN, GREEN, WHITE],
        "off the track"
    );
}

pub fn a_track_that_repeats_is_drawn_on_its_way_in_any_turn<S: TestBackend>() {
    let step = Duration::from_mins(10);
    let Some(mut stage) = S::open(80, 16, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let square = Rect::new(0.0, 0.0, 20.0, 16.0);
    scene[layer].quads.insert(square, QuadStyle::fill(BLUE));
    for (gone, x) in [(0.2, 20.0), (2.2, 20.0), (5.6, 40.0)] {
        let Some(start) = Instant::now().checked_sub(step.mul_f64(gone)) else {
            return;
        };
        let turn = [at(0.0), at(100.0), at(0.0)];
        scene.play_track(layer, Track::repeating(start, step, turn));
        stage.sync(&mut scene);
        let shot = stage.screenshot(WHITE);
        let seen = [x - 3.0, x + 3.0, x + 17.0, x + 23.0].map(|x: f32| shot.at(x as u32, 8));
        assert_eq!(seen, [WHITE, BLUE, BLUE, WHITE], "after {gone} steps");
        assert!(scene.is_playing());
    }
}

pub fn a_track_that_ended_leaves_its_layer_at_the_last_place<S: TestBackend>() {
    let (Some(mut stage), Some(track)) = (S::open(80, 16, 1.0), slow_track(61, at(0.0), at(40.0)))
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
        let shot = stage.screenshot(WHITE);
        assert_eq!(shot.at(50, 8), BLUE);
        assert_eq!(shot.at(10, 8), WHITE);
    }
}

pub fn a_layer_placed_again_leaves_its_track<S: TestBackend>() {
    let (Some(mut stage), Some(track)) = (S::open(80, 16, 1.0), slow_track(6, at(0.0), at(100.0)))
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
    let shot = stage.screenshot(WHITE);

    assert_eq!(shot.at(60, 8), BLUE);
    assert_eq!(shot.at(20, 8), WHITE, "off the track");
    assert!(!scene.is_playing());
}

fn fill_layer(scene: &mut Scene, stretch: [f32; 2], is_stretched: bool) {
    let layer = scene.push_layer();
    let [wider, taller] = stretch;
    let styles = [
        QuadStyle::shadow(Rgba::new(0, 0, 0, 160), 6.0).radius(12.0),
        QuadStyle::fill(BLUE).radius(12.0).border(3.0, GREEN),
        QuadStyle::gradient(RED, WHITE, 0.0),
        QuadStyle::fill(GREEN).radius(40.0),
        QuadStyle::fill(RED),
        QuadStyle::inner_shadow(BLUE, 6.0, [2.0, 3.0], 1.0).radius(9.0),
    ];
    let rects = [
        Rect::new(10.0, 10.0, 60.0, 44.0),
        Rect::new(10.0, 8.0, 60.0, 44.0),
        Rect::new(100.0, 10.0, 30.0, 30.0),
        Rect::new(10.0, 80.0, 50.0, 14.0),
        Rect::new(90.0, 80.0, 40.0, 0.0),
        Rect::new(108.0, 40.0, 26.0, 20.0),
    ];
    let drawn = |rect: Rect| {
        let (w, h) = (rect.w + wider, rect.h + taller);
        if is_stretched {
            rect
        } else {
            Rect { w, h, ..rect }
        }
    };
    for (rect, style) in rects.into_iter().zip(styles) {
        scene[layer].quads.insert(drawn(rect), style);
    }
    scene.atlas = Atlas::new(32, 32);
    let region = scene.atlas.allocate(16, 8).expect("room in the atlas");
    let slope: Vec<u8> = (0..16 * 8).map(|texel| (texel * 2) as u8).collect();
    scene.atlas.write(region, &slope);
    let [x, y, w, h] = region;
    for left in [70.0, 86.0] {
        let place = Rect::new(left, 60.0, 16.0, 8.0);
        let mask = GlyphStyle::new(x, y, w, h, GREEN);
        scene[layer].glyphs.insert(drawn(place), mask);
    }
    if is_stretched {
        scene[layer].set_stretch(stretch);
    }
}

pub fn a_stretched_layer_looks_as_one_with_larger_boxes<S: TestBackend>() {
    for stretch in [[20.0, 16.0], [0.0, 24.5], [-12.0, 6.0]] {
        let drawn = [true, false].map(|is_stretched| {
            let mut stage = S::open(170, 140, 1.0)?;
            let mut scene = Scene::new();
            fill_layer(&mut scene, stretch, is_stretched);
            stage.sync(&mut scene);
            Some(stage.screenshot(WHITE))
        });
        let [Some(stretched), Some(larger)] = drawn else {
            return;
        };
        let slack = if S::COUNTS_UPLOADS {
            0
        } else {
            COMPOSITOR_SLACK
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

pub fn a_box_stretches_along_the_track_of_its_layer<S: TestBackend>() {
    let stretched = |by: f32| Placement {
        stretch: [by, 0.0],
        ..Placement::default()
    };
    let way = slow_track(6, stretched(0.0), stretched(100.0));
    let (Some(mut stage), Some(track)) = (S::open(160, 40, 1.0), way) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let shadow = QuadStyle::shadow(GREEN, 2.0);
    (scene[layer].quads).insert(Rect::new(0.0, 20.0, 20.0, 20.0), shadow);
    (scene[layer].quads).insert(Rect::new(0.0, 0.0, 20.0, 16.0), QuadStyle::fill(BLUE));
    (scene[layer].quads).insert(Rect::new(0.0, 0.0, 0.0, 10.0), QuadStyle::fill(RED));
    scene.atlas = Atlas::new(16, 16);
    let [x, y, w, h] = scene.atlas.allocate(8, 8).expect("room in the atlas");
    scene.atlas.write([x, y, w, h], &[255; 64]);
    let mask = GlyphStyle::new(x, y, w, h, GREEN);
    (scene[layer].glyphs).insert(Rect::new(40.0, 0.0, 20.0, 16.0), mask);
    scene.play_track(layer, track);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);

    assert_eq!(shot.at(27, 13), BLUE, "a tenth of the way, 30 wide");
    assert_eq!(shot.at(33, 13), WHITE);
    assert_eq!(shot.at(7, 5), RED, "10 wide, from nothing");
    assert_eq!(shot.at(13, 5), BLUE);
    expect_near(&shot, (26, 30), GREEN, "the shadow as well");
    expect_near(&shot, (35, 30), WHITE, "past the shadow");
    expect_near(&shot, (67, 8), GREEN, "what a glyph covers");
    assert_eq!(shot.at(73, 8), WHITE, "past it");
    let hit = scene.hit_test(27.0, 13.0);
    assert_eq!(hit.map(|hit| hit.layer), Some(layer), "touched where it is");
    assert!(scene.hit_test(33.0, 13.0).is_none());

    scene[layer].place(Placement::default());
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(18, 13), BLUE);
    assert_eq!(shot.at(22, 13), WHITE, "off the track");
    assert_eq!(shot.at(3, 5), BLUE, "nothing again");
    assert_eq!([shot.at(58, 8), shot.at(62, 8)], [GREEN, WHITE]);
}
