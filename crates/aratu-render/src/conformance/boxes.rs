//! What a box paints, over which others, and what it hides.

use aratu_scene::{Corners, PAGE_SLOTS, Placement, QuadStyle, Rect, Rgba, Scene, Store};

use super::random::Random;
use super::{
    BLUE, COMPOSITOR_SLACK, GREEN, RECT_BYTES, RED, SMOOTH_SLACK, Stage, WHITE, expect_draw_calls,
    expect_near, expect_upload,
};
use crate::{Looks, SyncStats, Viewport};

pub fn a_quad_has_a_fill_a_border_and_round_corners<S: Stage>() {
    let Some(mut stage) = S::open(64, 80, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].quads.insert(
        Rect::new(10.0, 10.0, 40.0, 40.0),
        QuadStyle::fill(RED).radius(10.0).border(2.0, BLUE),
    );

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    expect_draw_calls::<S>(&shot, 1);
    assert_eq!(shot.at(30, 30), RED, "center");
    assert_eq!(shot.at(30, 13), RED, "just inside the border");
    assert_eq!(shot.at(30, 10), BLUE, "top edge");
    assert_eq!(shot.at(49, 30), BLUE, "right edge");
    assert_eq!(shot.at(2, 2), WHITE, "outside");
    assert_eq!(
        shot.at(11, 11),
        WHITE,
        "inside the bounds, outside the corner"
    );
    assert_eq!(shot.at(30, 60), WHITE, "below");
}

/// Boxes large enough for a shader of their own, each one covering part of the one before it.
pub fn boxes_of_every_kind_paint_in_the_order_of_their_slots<S: Stage>() {
    let Some(mut stage) = S::open(400, 400, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let colors = [RED, GREEN, BLUE];
    let kinds: [fn(Rgba) -> QuadStyle; 4] = [
        QuadStyle::fill,
        |color| QuadStyle::shadow(color, 1.0),
        |color| QuadStyle::fill(color).border(2.0, color),
        |color| QuadStyle::gradient(color, color, 0.0).radius(4.0),
    ];
    let mut ids = Vec::new();
    for step in 0..12 {
        let rect = Rect::new(step as f32 * 10.0, step as f32 * 10.0, 280.0, 280.0);
        let style = kinds[step * 7 % 4](colors[step % 3]);
        ids.push(scene[layer].quads.insert(rect, style));
    }
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    for step in 0..12_u32 {
        let (near, color) = (step * 10 + 5, colors[step as usize % 3]);
        expect_near(&shot, (near, near), color, &format!("step {step}"));
        expect_near(&shot, (near, 270), color, &format!("step {step}"));
    }

    for (step, id) in ids.iter().enumerate() {
        let style = kinds[step % 4](colors[(step + 1) % 3]);
        scene[layer].quads.set_style(*id, style);
    }
    scene[layer].quads.remove(ids[6]);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    for step in (0..12_u32).filter(|step| *step != 6) {
        let (near, color) = (step * 10 + 5, colors[(step as usize + 1) % 3]);
        expect_near(&shot, (near, near), color, &format!("changed step {step}"));
    }
    expect_near(&shot, (65, 65), colors[0], "step 5, once 6 is gone");
}

/// Whether some box of a store would be drawn without the part another hides.
fn leaves_something_out(boxes: &Store<QuadStyle>, viewport: Viewport) -> bool {
    let (mut looks, mut found) = (Looks::default(), false);
    looks.sync(boxes, viewport);
    let all = Rect::new(-1e6, -1e6, 2e6, 2e6);
    looks.runs(0, all, &Placement::default(), |_, ahead, _| {
        found |= ahead > 0
    });
    found
}

/// Large boxes of every kind at any place, in one layer and with a layer for each.
pub fn boxes_that_hide_others_look_as_if_each_was_drawn_whole<S: Stage>() {
    let viewport = Viewport {
        width: 380,
        height: 280,
        scale: 2.0,
    };
    let open = || S::open(viewport.width, viewport.height, viewport.scale);
    let (Some(mut one), Some(mut other)) = (open(), open()) else {
        return;
    };
    let slack = match S::COUNTS_UPLOADS {
        true => SMOOTH_SLACK,
        false => COMPOSITOR_SLACK,
    };
    let (mut together, mut apart) = (Scene::new(), Scene::new());
    let mut left_out = 0;
    for seed in 1..=12 {
        let mut random = Random(seed);
        let layer = together.push_layer();
        let mut layers = Vec::new();
        let mut rect = Rect::new(4.3, 3.7, 181.0, 133.0);
        for step in 0..10 {
            let [x, y] = [0; 2].map(|_| random.below(160) as f32 / 16.0);
            rect = match seed % 3 {
                0 => Rect::new(rect.x + x, rect.y + y, rect.w - 1.7 * x, rect.h - 1.4 * y),
                1 if step % 2 == 1 => rect,
                _ => Rect::new(4.0 * x, 3.0 * y, 90.3 + 6.0 * y, 71.8 + 5.0 * x),
            };
            let (color, end) = (random.color(), random.color());
            let blur = 1.0 + random.below(20) as f32;
            let style = match random.below(if step % 2 == 1 { 4 } else { 6 }) {
                0 | 1 => QuadStyle::fill(color),
                2 => QuadStyle::fill(color).border(1.5, end),
                3 => QuadStyle::gradient(color, end, 0.7),
                _ => QuadStyle::shadow(color, blur),
            };
            let style = style.radius(random.pick(&[0.0, 0.0, 6.0, 18.5, 60.0]));
            together[layer].quads.insert(rect, style);
            let alone = apart.push_layer();
            apart[alone].quads.insert(rect, style);
            layers.push(alone);
        }
        left_out += u32::from(leaves_something_out(&together[layer].quads, viewport));
        one.sync(&mut together);
        other.sync(&mut apart);
        let shots = [one.shoot(WHITE), other.shoot(WHITE)];
        let rows = 0..viewport.height;
        for (x, y) in rows.flat_map(|y| (0..viewport.width).map(move |x| (x, y))) {
            let [Rgba(here), Rgba(there)] = [0, 1].map(|at| shots[at].at(x, y));
            let mut channels = here.iter().zip(there);
            assert!(
                channels.all(|(a, b)| a.abs_diff(b) <= slack),
                "seed {seed}, ({x}, {y}): {here:?} together and {there:?} apart",
            );
        }
        together.remove_layer(layer);
        layers.into_iter().for_each(|id| apart.remove_layer(id));
    }
    assert!(left_out > 8, "only {left_out} of them leave something out");
}

pub fn what_a_box_over_everything_hides_shows_once_it_leaves<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let [below, above] = [scene.push_layer(), scene.push_layer()];
    let whole = Rect::new(0.0, 0.0, 64.0, 64.0);
    let small = |x: f32| Rect::new(x, 10.0, 20.0, 20.0);
    scene[below].quads.insert(small(0.0), QuadStyle::fill(RED));
    scene[above].quads.insert(small(30.0), QuadStyle::fill(RED));
    let cover = scene[above].quads.insert(whole, QuadStyle::fill(BLUE));
    scene[above]
        .quads
        .insert(small(40.0), QuadStyle::fill(GREEN));
    let mut shoot = |scene: &mut Scene| {
        stage.sync(scene);
        let shot = stage.shoot(WHITE);
        [(5, 15), (35, 15), (45, 15), (5, 50)].map(|(x, y)| shot.at(x, y))
    };
    assert_eq!(
        shoot(&mut scene),
        [BLUE, BLUE, GREEN, BLUE],
        "over everything"
    );

    scene[above].set_offset([32.0, 0.0]);
    assert_eq!(shoot(&mut scene), [RED, BLUE, BLUE, WHITE], "to one side");

    scene[above].set_offset([0.0, 0.0]);
    scene[above].set_opacity(0.0);
    assert_eq!(shoot(&mut scene), [RED, WHITE, WHITE, WHITE], "faded out");

    scene[above].set_opacity(1.0);
    scene[above].quads.remove(cover);
    assert_eq!(shoot(&mut scene), [RED, RED, GREEN, WHITE], "removed");
}

pub fn what_is_hidden_or_out_of_sight_costs_no_draw_call<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let [below, above] = [scene.push_layer(), scene.push_layer()];
    let small = Rect::new(0.0, 0.0, 20.0, 20.0);
    let whole = Rect::new(0.0, 0.0, 64.0, 64.0);
    let mut calls = |scene: &mut Scene| {
        stage.sync(scene);
        stage.shoot(WHITE).draw_calls
    };
    for _ in 0..PAGE_SLOTS {
        scene[below].quads.insert(small, QuadStyle::fill(RED));
    }
    let far = scene[below].quads.insert(small, QuadStyle::fill(RED));
    scene[above].quads.insert(small, QuadStyle::fill(RED));
    assert_eq!(calls(&mut scene), 2, "one for each layer");

    let cover = scene[above].quads.insert(whole, QuadStyle::fill(BLUE));
    assert_eq!(calls(&mut scene), 0, "all hidden by the color of the frame");
    scene[above].quads.insert(small, QuadStyle::fill(GREEN));
    assert_eq!(calls(&mut scene), 1, "what is above it");
    scene[above].quads.remove(cover);

    scene[below].set_offset([0.0, 100.0]);
    assert_eq!(calls(&mut scene), 1, "the layer below is out of sight");
    let near = Rect::new(0.0, -100.0, 20.0, 20.0);
    scene[below].quads.set_rect(far, near);
    assert_eq!(calls(&mut scene), 2, "but for its second page");
}

pub fn only_the_corners_asked_for_are_round<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let style = QuadStyle::fill(RED).radius(16.0);
    let style = style.corners(Corners::TOP_LEFT | Corners::BOTTOM_RIGHT);
    let rect = Rect::new(10.0, 10.0, 40.0, 40.0);
    let id = scene[layer].quads.insert(rect, style);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(11, 11), WHITE, "top left");
    assert_eq!(shot.at(48, 48), WHITE, "bottom right");
    assert_eq!(shot.at(49, 10), RED, "top right");
    assert_eq!(shot.at(10, 49), RED, "bottom left");
    assert_eq!(shot.at(30, 30), RED, "the middle");

    let style = QuadStyle::fill(RED).radius(16.0).border(2.0, BLUE);
    scene[layer].quads.set_style(id, style);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    for corner in [(11, 11), (48, 48), (48, 11), (11, 48)] {
        assert_eq!(shot.at(corner.0, corner.1), WHITE, "all four, {corner:?}");
    }
    assert_eq!(shot.at(30, 10), BLUE, "with a border");
}

pub fn a_radius_past_half_the_box_makes_a_pill<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let pill = QuadStyle::fill(RED).radius(999.0);
    let rect = Rect::new(4.0, 4.0, 40.0, 20.0);
    let id = scene[layer].quads.insert(rect, pill);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(5, 5), WHITE, "round to half its height");
    assert_eq!(shot.at(16, 5), RED, "and straight past it");
    assert_eq!(shot.at(5, 14), RED, "to its very end");

    let taller = Rect::new(4.0, 4.0, 40.0, 40.0);
    scene[layer].quads.set_rect(id, taller);
    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);
    assert_eq!(shot.at(8, 8), WHITE, "a circle once it is as tall");
    assert_eq!(shot.at(24, 5), RED);
    assert_eq!(shot.at(24, 42), RED);
}

pub fn a_removed_quad_leaves_nothing_behind<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let gone = scene[layer]
        .quads
        .insert(Rect::new(10.0, 10.0, 20.0, 20.0), QuadStyle::fill(RED));
    scene[layer]
        .quads
        .insert(Rect::new(40.0, 10.0, 20.0, 20.0), QuadStyle::fill(BLUE));
    stage.sync(&mut scene);

    scene[layer].quads.remove(gone);
    let removed = stage.sync(&mut scene);
    let two_rects = SyncStats {
        bytes: 2 * RECT_BYTES,
        writes: 1,
    };
    expect_upload::<S>(removed, two_rects, "the page with the two quads");

    let shot = stage.shoot(WHITE);
    for (x, y) in [(20, 20), (10, 10), (0, 0), (63, 63)] {
        assert_eq!(shot.at(x, y), WHITE, "({x}, {y})");
    }
    assert_eq!(shot.at(50, 20), BLUE);
}

pub fn later_slots_and_later_layers_paint_on_top<S: Stage>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let below = scene.push_layer();
    let above = scene.push_layer();
    scene[below]
        .quads
        .insert(Rect::new(0.0, 0.0, 30.0, 30.0), QuadStyle::fill(RED));
    scene[below]
        .quads
        .insert(Rect::new(10.0, 10.0, 30.0, 30.0), QuadStyle::fill(BLUE));
    scene[above].quads.insert(
        Rect::new(20.0, 20.0, 30.0, 30.0),
        QuadStyle::fill(Rgba::BLACK),
    );

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    expect_draw_calls::<S>(&shot, 2);
    assert_eq!(shot.at(5, 5), RED);
    assert_eq!(shot.at(15, 15), BLUE, "the later slot covers the earlier");
    assert_eq!(shot.at(25, 25), Rgba::BLACK, "the upper layer covers both");
}

pub fn logical_pixels_scale_with_the_display<S: Stage>() {
    let Some(mut stage) = S::open(128, 128, 2.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(10.0, 10.0, 40.0, 40.0), QuadStyle::fill(RED));

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    assert_eq!(shot.at(18, 18), WHITE);
    assert_eq!(shot.at(20, 20), RED, "the edge lands on a device pixel");
    assert_eq!(shot.at(99, 99), RED);
    assert_eq!(shot.at(100, 100), WHITE);
}

pub fn a_translucent_fill_blends_with_what_is_below<S: Stage>() {
    let Some(mut stage) = S::open(16, 16, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].quads.insert(
        Rect::new(0.0, 0.0, 16.0, 16.0),
        QuadStyle::fill(Rgba::new(255, 0, 0, 128)),
    );

    stage.sync(&mut scene);
    let Rgba([r, g, b, a]) = stage.shoot(WHITE).at(8, 8);

    assert_eq!((r, a), (255, 255));
    assert!(
        (126..=128).contains(&g) && (126..=128).contains(&b),
        "got ({g}, {b})"
    );
}

pub fn a_translucent_border_shows_the_fill_beneath_it<S: Stage>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].quads.insert(
        Rect::new(4.0, 4.0, 24.0, 24.0),
        QuadStyle::fill(BLUE).border(4.0, Rgba::new(255, 0, 0, 128)),
    );

    stage.sync(&mut scene);
    let shot = stage.shoot(WHITE);

    let Rgba([r, g, b, a]) = shot.at(6, 16);
    assert_eq!(
        (g, a),
        (0, 255),
        "red over blue, with no white showing through"
    );
    assert!(
        (127..=129).contains(&r) && (126..=128).contains(&b),
        "got ({r}, {b})"
    );
    assert_eq!(shot.at(16, 16), BLUE, "inside the border");
    assert_eq!(shot.at(1, 16), WHITE, "outside");
}
