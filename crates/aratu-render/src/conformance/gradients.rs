//! Gradients of two colors, which are in a style, and those that are among the ramps of a scene.

use std::f32::consts::PI;

use aratu_scene::{Clip, Gradient, QuadStyle, Radii, Rect, Rgba, Scene, Transform};

use super::corners::is_alike;
use super::{BLUE, GREEN, RED, TestBackend, WHITE, expect_bytes, expect_draw_calls, expect_near};

const GLASS: Rgba = Rgba::new(255, 0, 0, 128);

// What a point of a gradient looks like over a color, `along` it.
fn color_at(gradient: &Gradient, along: f32, below: Rgba) -> Rgba {
    let stops: Vec<(f32, Rgba)> = gradient.stops().collect();
    let after = stops.partition_point(|(place, _)| *place <= along);
    let [(low, from), (high, to)] =
        [after.saturating_sub(1), after.min(stops.len() - 1)].map(|at| stops[at]);
    let part = ((along - low) / (high - low).max(1e-6)).clamp(0.0, 1.0);
    from.over(below).mix(to.over(below), part)
}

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

pub fn a_gradient_that_fades_keeps_its_color<S: TestBackend>() {
    let Some(mut stage) = S::open(80, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let fading = [
        Gradient::new([WHITE, Rgba::TRANSPARENT]),
        Gradient::new([GLASS, BLUE]),
        Gradient::new([Rgba::TRANSPARENT, GREEN, Rgba::TRANSPARENT]),
        Gradient::new([GREEN, GLASS, WHITE]),
    ];
    for (at, gradient) in (0_u8..).zip(&fading) {
        let style = scene.gradient_style(gradient);
        let rect = Rect::new(20.0 * f32::from(at), 0.0, 20.0, 64.0);
        scene[layer].quads.insert(rect, style);
    }
    stage.sync(&mut scene);
    let shot = stage.screenshot(Rgba::BLACK);
    for (x, gradient) in [10, 30, 50, 70].into_iter().zip(&fading) {
        for y in [0, 13, 31, 32, 50, 63] {
            let expected = color_at(gradient, (y as f32 + 0.5) / 64.0, Rgba::BLACK);
            expect_near(&shot, (x, y), expected, "faded");
        }
    }
}

pub fn a_gradient_goes_through_all_its_colors<S: TestBackend>() {
    let Some(mut stage) = S::open(120, 80, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let stops = [
        (0.0, RED),
        (0.2, GREEN),
        (0.6, BLUE),
        (0.6, WHITE),
        (0.9, GREEN),
    ];
    let down = Gradient::new(stops);
    let across = down.clone().angle(PI / 2.0);
    let boxes = [
        (Rect::new(5.0, 5.0, 40.0, 70.0), &down),
        (Rect::new(50.0, 5.0, 60.0, 70.0), &across),
    ];
    let quads = boxes.map(|(rect, gradient)| {
        let style = scene.gradient_style(gradient);
        scene[layer].quads.insert(rect, style)
    });
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    for at in [0, 9, 14, 30, 44, 47, 60, 69] {
        let expected = color_at(&down, (at as f32 + 0.5) / 70.0, WHITE);
        expect_near(&shot, (20, 5 + at), expected, "down");
    }
    for at in [0, 8, 12, 25, 34, 40, 52, 59] {
        let expected = color_at(&across, (at as f32 + 0.5) / 60.0, WHITE);
        expect_near(&shot, (50 + at, 30), expected, "across");
    }
    assert_eq!(shot.at(47, 30), WHITE, "between them");

    let shorter = Rect::new(5.0, 5.0, 40.0, 35.0);
    scene[layer].quads.set_rect(quads[0], shorter);
    let even = Gradient::new([RED, GREEN, BLUE]).angle(PI / 2.0);
    let style = scene.gradient_style(&even);
    scene[layer].quads.set_style(quads[1], style);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    expect_near(&shot, (20, 22), color_at(&down, 0.5, WHITE), "shorter");
    assert_eq!(shot.at(20, 60), WHITE, "where it was");
    for at in [0, 15, 29, 45, 59] {
        let expected = color_at(&even, (at as f32 + 0.5) / 60.0, WHITE);
        expect_near(&shot, (50 + at, 30), expected, "with other colors");
    }
}

pub fn a_gradient_is_scaled_by_axis_with_its_box<S: TestBackend>() {
    let Some(mut stage) = S::open(100, 60, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let radians = 135.0_f32.to_radians();
    let colors = Gradient::new([RED, GREEN, BLUE]).angle(radians);
    let ramp = scene.gradient_style(&colors);
    let of_two = QuadStyle::gradient(RED, BLUE, radians);
    let [upper, lower] = [(ramp, 5.0), (of_two, 31.0)].map(|(style, top)| {
        let square = Rect::new(30.0, 2.0 * top, 40.0, 40.0);
        scene[layer].quads.insert(square, style);
        top as u32
    });
    let by_axis = Transform::around_axes([50.0, 0.0], [2.0, 0.5], 0.0);
    scene[layer].set_transform(by_axis);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    for (x, y) in [(0, 0), (79, 0), (0, 19), (79, 19), (30, 12), (60, 5)] {
        let along = f32::midpoint((x as f32 + 0.5) / 80.0, (y as f32 + 0.5) / 20.0);
        let there = |top: u32| (10 + x, top + y);
        expect_near(&shot, there(upper), color_at(&colors, along, WHITE), "ramp");
        expect_near(&shot, there(lower), RED.mix(BLUE, along), "of two colors");
    }
}

pub fn a_line_between_two_points_is_straight_or_stretched_with_its_box<S: TestBackend>() {
    let Some(mut stage) = S::open(110, 150, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let colors = Gradient::new([RED, GREEN]);
    let lines = [
        colors.clone().between([0.25, 0.5], [0.75, 0.5]),
        colors.clone().between([0.0, 0.0], [1.0, 1.0]),
        colors.stretched_between([0.0, 0.0], [1.0, 1.0]),
    ];
    let size = [100.0, 40.0];
    for (row, gradient) in (0_u8..).zip(&lines) {
        let style = scene.gradient_style(gradient);
        let y = 5.0 + 50.0 * f32::from(row);
        let rect = Rect::new(5.0, y, size[0], size[1]);
        scene[layer].quads.insert(rect, style);
    }
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    for (top, gradient) in [5, 55, 105].into_iter().zip(&lines) {
        for (x, y) in [(0, 0), (99, 39), (99, 0), (0, 39), (50, 20), (30, 7)] {
            let point = [x as f32 + 0.5, y as f32 + 0.5];
            let part = [0, 1].map(|axis| point[axis] / size[axis]);
            let expected = color_at(gradient, gradient.along(size).at(part), WHITE);
            expect_near(&shot, (5 + x, top + y), expected, "along the line");
        }
    }
}

pub fn a_gradient_looks_the_same_wherever_its_colors_are_kept<S: TestBackend>() {
    const SIDE: u32 = 60;
    let open = || S::open(SIDE, SIDE, 1.0);
    let colors = Gradient::new([RED, GLASS]);
    let angles = [0.0, PI / 2.0, 2.2, 5.4];
    let radii = [
        Radii::NONE,
        Radii::all(9.0),
        Radii::each([30.0, 0.0, 4.0, 12.0]),
    ];
    for (radians, radii) in angles.into_iter().zip(radii.into_iter().cycle()) {
        let in_style = colors.clone().angle(radians);
        let middle = Rgba::new(255, 0, 0, 192);
        let in_image = Gradient::new([RED, middle, GLASS]).angle(radians);
        let shots = [in_style, in_image].map(|gradient| {
            let mut stage = open()?;
            let mut scene = Scene::new();
            let layer = scene.push_layer();
            let style = scene.gradient_style(&gradient).with_radii(radii);
            let quads = &mut scene[layer].quads;
            quads.insert(Rect::new(4.25, 6.5, 50.0, 40.0), style);
            scene[layer].set_opacity(0.8);
            let clip = Rect::new(10.0, 0.0, 60.0, 60.0);
            scene[layer].set_clip(Some(Clip::rounded(clip, Radii::NONE)));
            stage.sync(&mut scene);
            Some(stage.screenshot(BLUE))
        });
        let [Some(in_style), Some(in_image)] = shots else {
            return;
        };
        for (x, y) in (0..SIDE).flat_map(|y| (0..SIDE).map(move |x| (x, y))) {
            let color = in_image.at(x, y);
            assert!(
                is_alike::<S>(color, (x, y), |x, y| in_style.at(x, y), SIDE),
                "at {radians}, ({x}, {y}): {color:?} for {:?}",
                in_style.at(x, y)
            );
        }
    }
}

pub fn a_gradient_that_changes_in_each_frame_looks_as_it_is_now<S: TestBackend>() {
    let Some(mut stage) = S::open(60, 40, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let still = Gradient::new([BLUE, WHITE, RED]);
    let style = scene.gradient_style(&still);
    let quads = &mut scene[layer].quads;
    quads.insert(Rect::new(0.0, 0.0, 30.0, 40.0), style);
    let changing = quads.insert(Rect::new(30.0, 0.0, 30.0, 40.0), style);
    for frame in 0..40_u8 {
        let middle = Rgba::rgb(0, 6 * frame, 255 - 6 * frame);
        let now = Gradient::new([RED, middle, BLUE]);
        let style = scene.gradient_style(&now);
        scene[layer].quads.set_style(changing, style);
        if frame % 3 == 1 {
            continue;
        }
        stage.sync(&mut scene);
        let shot = stage.screenshot(WHITE);
        for (x, gradient) in [(15, &still), (45, &now)] {
            for y in [0, 12, 20, 39] {
                let expected = color_at(gradient, (y as f32 + 0.5) / 40.0, WHITE);
                expect_near(&shot, (x, y), expected, &format!("frame {frame}"));
            }
        }
    }
    let nothing = stage.sync(&mut scene);
    expect_bytes::<S>(nothing, 0, "nothing changed");
}
