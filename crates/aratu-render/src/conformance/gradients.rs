//! Gradients along the sides of a box and at an angle.

use std::f32::consts::PI;

use aratu_scene::{QuadStyle, Rect, Scene};

use super::{BLUE, GREEN, RED, TestBackend, WHITE, expect_draw_calls, expect_near};

pub fn a_gradient_goes_from_one_color_to_the_other<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let down = QuadStyle::gradient(RED, BLUE, PI);
    let id = scene[layer]
        .quads
        .insert(Rect::new(8.0, 8.0, 48.0, 48.0), down);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    expect_draw_calls::<S>(&shot, 1);
    for (y, x) in [(8, 9), (20, 30), (32, 54), (55, 20)] {
        let part = (y as f32 + 0.5 - 8.0) / 48.0;
        expect_near(&shot, (x, y), RED.mix(BLUE, part), "down");
    }
    assert_eq!(shot.at(4, 30), WHITE, "outside");

    let shorter = Rect::new(8.0, 8.0, 48.0, 16.0);
    scene[layer].quads.set_rect(id, shorter);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    expect_near(&shot, (30, 16), RED.mix(BLUE, 8.5 / 16.0), "shorter");
    assert_eq!(shot.at(30, 30), WHITE, "where it was");

    let round = QuadStyle::gradient(GREEN, BLUE, 0.0).radius(8.0);
    scene[layer].quads.set_style(id, round);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    expect_near(&shot, (30, 23), GREEN.mix(BLUE, 0.5 / 16.0), "up");
    expect_near(&shot, (30, 8), GREEN.mix(BLUE, 15.5 / 16.0), "up");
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
        let expected = RED.mix(BLUE, along(x, y));
        expect_near(&shot, (x, y), expected, "as far along at 45 degrees");
    }
}
