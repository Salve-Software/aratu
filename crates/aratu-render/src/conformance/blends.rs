use aratu_scene::{Corners, QuadStyle, Rect, Rgba, Scene};

use super::{BLUE, GREEN, RED, TestBackend, WHITE, expect_draw_calls, expect_near};

fn mix(from: Rgba, to: Rgba, part: f32) -> Rgba {
    let mut mixed = [0; 4];
    for (at, mixed) in mixed.iter_mut().enumerate() {
        let (from, to) = (f32::from(from.0[at]), f32::from(to.0[at]));
        *mixed = (from + (to - from) * part).round() as u8;
    }
    Rgba(mixed)
}

pub fn a_gradient_goes_from_one_color_to_the_other<S: TestBackend>() {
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
    let shot = stage.screenshot(WHITE);
    expect_draw_calls::<S>(&shot, 1);
    for (y, x) in [(8, 9), (20, 30), (32, 54), (55, 20)] {
        let part = (y as f32 + 0.5 - 8.0) / 48.0;
        expect_near(&shot, (x, y), mix(RED, BLUE, part), "down");
    }
    assert_eq!(shot.at(4, 30), WHITE, "outside");

    let shorter = Rect::new(8.0, 8.0, 48.0, 16.0);
    scene[layer].quads.set_rect(id, shorter);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    expect_near(&shot, (30, 16), mix(RED, BLUE, 8.5 / 16.0), "shorter");
    assert_eq!(shot.at(30, 30), WHITE, "where it was");

    let round = QuadStyle::gradient(GREEN, BLUE, 0.0).radius(8.0);
    scene[layer].quads.set_style(id, round);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    expect_near(&shot, (30, 23), mix(GREEN, BLUE, 0.5 / 16.0), "up");
    expect_near(&shot, (30, 8), mix(GREEN, BLUE, 15.5 / 16.0), "up");
    assert_eq!(shot.at(8, 8), WHITE, "with round corners");
}

pub fn a_gradient_follows_its_angle_and_its_box<S: TestBackend>() {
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
    let shot = stage.screenshot(WHITE);
    let along = |x: u32, y: u32| (x as f32 + 0.5 - 10.0 + y as f32 + 0.5 - 10.0) / 120.0;
    for (x, y) in [(10, 10), (89, 49), (89, 10), (10, 49), (50, 30), (30, 45)] {
        let expected = mix(RED, BLUE, along(x, y));
        expect_near(&shot, (x, y), expected, "as far along at 45 degrees");
    }
}

pub fn a_shadow_fades_over_its_blur<S: TestBackend>() {
    let Some(mut stage) = S::open(100, 100, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let shadow = QuadStyle::shadow(BLUE, 10.0);
    let rect = Rect::new(25.5, 25.5, 50.0, 50.0);
    let id = scene[layer].quads.insert(rect, shadow);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    expect_draw_calls::<S>(&shot, 1);
    let shade = |coverage| mix(WHITE, BLUE, coverage);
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
    let shot = stage.screenshot(WHITE);
    expect_near(&shot, (45, 50), shade(0.5), "its new edge");
    expect_near(&shot, (70, 50), WHITE, "where it was");
}

pub fn a_shadow_has_the_corners_of_its_box<S: TestBackend>() {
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
    let shot = stage.screenshot(WHITE);
    for (x, y) in [(27, 27), (72, 27), (27, 72)] {
        assert_eq!(shot.at(x, y), WHITE, "past a round corner, ({x}, {y})");
    }
    let Rgba([level, ..]) = shot.at(72, 72);
    assert!(level < 60, "inside the square one: {level}");
    expect_near(&shot, (50, 50), Rgba::BLACK, "the middle");
}

pub fn a_slot_shows_whatever_comes_after_a_shadow_or_a_gradient<S: TestBackend>() {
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
        let shot = stage.screenshot(WHITE);
        let mut only = Scene::new();
        let layer = only.push_layer();
        only[layer].quads.insert(rect, style);
        let Some(mut fresh) = S::open(48, 48, 1.0) else {
            return;
        };
        fresh.sync(&mut only);
        let alone = fresh.screenshot(WHITE);
        for (x, y) in [(24, 24), (16, 24), (12, 24), (24, 13), (17, 17), (40, 24)] {
            expect_near(&shot, (x, y), alone.at(x, y), "as in a new slot");
        }
    }
    scene[layer].quads.remove(id);
    stage.sync(&mut scene);
    assert_eq!(
        stage.screenshot(WHITE).at(12, 24),
        WHITE,
        "nothing left behind"
    );
}
