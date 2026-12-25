//! Shadows inside of a box, against the light that comes through the hole they are around.

use aratu_scene::{QuadStyle, Radii, Rect, Rgba, Scene};

use super::{BLUE, Screenshot, TestBackend, WHITE, expect_draw_calls, expect_near};

const SIDE: u32 = 100;
// Four rows of a hole stand for all of them at its corners.
const SLACK: u8 = 8;

fn shown<S: TestBackend>(rect: Rect, style: QuadStyle) -> Option<Screenshot> {
    let mut stage = S::open(SIDE, SIDE, 1.0)?;
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].quads.insert(rect, style);
    stage.sync(&mut scene);
    Some(stage.screenshot(WHITE))
}

fn is_in(rect: Rect, radii: [f32; 4], [x, y]: [f32; 2]) -> bool {
    let Rect {
        x: left,
        y: top,
        w,
        h,
    } = rect;
    let from = [
        [x - left, y - top],
        [left + w - x, y - top],
        [x - left, top + h - y],
        [left + w - x, top + h - y],
    ];
    from.iter().zip(radii).all(|([across, down], radius)| {
        let (into_x, into_y) = (radius - across, radius - down);
        let is_past_arc = into_x > 0.0 && into_y > 0.0 && into_x.hypot(into_y) > radius;
        *across >= 0.0 && *down >= 0.0 && !is_past_arc
    })
}

// The part of the light at a point that a hole lets through, one square of half a pixel at a time.
fn light(hole: Rect, radii: [f32; 4], [x, y]: [f32; 2], deviation: f32) -> f32 {
    let steps = (deviation * 8.0) as i32;
    let weight = |away: f32| (-0.5 * (away / deviation).powi(2)).exp();
    let mut sums = [0.0; 2];
    for (across, down) in (-steps..=steps).flat_map(|y| (-steps..=steps).map(move |x| (x, y))) {
        let [across, down] = [across, down].map(|step| 0.125 + 0.5 * step as f32);
        let share = weight(across) * weight(down);
        let is_lit = is_in(hole, radii, [x + across, y + down]);
        sums[0] += if is_lit { share } else { 0.0 };
        sums[1] += share;
    }
    sums[0] / sums[1]
}

pub fn an_inner_shadow_fades_from_the_edges_of_its_box<S: TestBackend>() {
    let shadow = QuadStyle::inner_shadow(BLUE, 10.0, [0.0; 2], 0.0);
    let Some(shot) = shown::<S>(Rect::new(20.0, 20.0, 60.0, 60.0), shadow) else {
        return;
    };
    expect_draw_calls::<S>(&shot, 1);
    let shade = |coverage| WHITE.mix(BLUE, coverage);
    for (into, coverage) in [(0, 0.46), (5, 0.136), (10, 0.018), (18, 0.0)] {
        expect_near(&shot, (20 + into, 50), shade(coverage), "from the left");
        expect_near(&shot, (79 - into, 50), shade(coverage), "from the right");
        expect_near(&shot, (50, 20 + into), shade(coverage), "from the top");
        expect_near(&shot, (50, 79 - into), shade(coverage), "from the bottom");
    }
    for (x, y) in [(18, 50), (81, 50), (50, 18), (50, 81)] {
        assert_eq!(shot.at(x, y), WHITE, "outside, at ({x}, {y})");
    }
}

pub fn an_inner_shadow_is_of_all_around_a_hole<S: TestBackend>() {
    let shadow = QuadStyle::inner_shadow(BLUE, 0.0, [4.0, -6.0], 3.0);
    let Some(shot) = shown::<S>(Rect::new(20.0, 20.0, 60.0, 60.0), shadow) else {
        return;
    };
    for (at, what) in [
        ((24, 50), "at the left, by the offset and the spread"),
        ((50, 74), "at the bottom"),
    ] {
        assert_eq!(shot.at(at.0, at.1), BLUE, "{what}");
    }
    for at in [(28, 50), (50, 69), (78, 50), (50, 21), (50, 50)] {
        assert_eq!(shot.at(at.0, at.1), WHITE, "in the hole, at {at:?}");
    }
    let closed = QuadStyle::inner_shadow(BLUE, 4.0, [0.0; 2], 40.0);
    let Some(shot) = shown::<S>(Rect::new(20.0, 20.0, 60.0, 60.0), closed) else {
        return;
    };
    for at in [(50, 50), (21, 21)] {
        expect_near(&shot, at, BLUE, "no hole is left");
    }
    assert_eq!(shot.at(18, 50), WHITE);
}

pub fn the_corners_of_an_inner_shadow_go_along_those_of_its_box<S: TestBackend>() {
    let rect = Rect::new(10.0, 10.0, 80.0, 70.0);
    let (offset, spread) = ([3.0, 5.0], 2.0);
    let radii = [24.0, 0.0, 12.0, 30.0];
    let shadow = QuadStyle::inner_shadow(Rgba::BLACK, 12.0, offset, spread);
    let Some(shot) = shown::<S>(rect, shadow.with_radii(Radii::each(radii))) else {
        return;
    };
    let hole = Rect::new(
        rect.x + offset[0] + spread,
        rect.y + offset[1] + spread,
        rect.w - 2.0 * spread,
        rect.h - 2.0 * spread,
    );
    let smaller = radii.map(|radius| if radius > 0.0 { radius - spread } else { 0.0 });
    for (x, y) in (12..88)
        .step_by(6)
        .flat_map(|x| (12..78).step_by(6).map(move |y| (x, y)))
    {
        let point = [x as f32 + 0.5, y as f32 + 0.5];
        let is_well_inside = [[-2.0, 0.0], [2.0, 0.0], [0.0, -2.0], [0.0, 2.0]]
            .iter()
            .all(|by| is_in(rect, radii, [point[0] + by[0], point[1] + by[1]]));
        if !is_well_inside {
            continue;
        }
        let expected = light(hole, smaller, point, 6.0) * 255.0;
        let Rgba([shown, ..]) = shot.at(x, y);
        let off = (f32::from(shown) - expected).abs();
        assert!(
            off <= f32::from(SLACK),
            "({x}, {y}): {shown} for {expected}"
        );
    }
    for (x, y) in [(12, 12), (12, 77), (85, 75)] {
        assert_eq!(shot.at(x, y), WHITE, "past a round corner, ({x}, {y})");
    }
}
