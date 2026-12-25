use aratu_scene::{QuadStyle, Rect, Rgba, Scene, Transform};

use super::{BLUE, GREEN, RED, TestBackend, WHITE, expect_draw_calls, expect_upload};
use crate::SyncStats;

pub fn a_clipped_layer_paints_only_inside_its_clip<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 2.0) else {
        return;
    };
    let mut scene = Scene::new();
    let below = scene.push_layer();
    let above = scene.push_layer();
    let whole = Rect::new(0.0, 0.0, 32.0, 32.0);
    scene[below].quads.insert(whole, QuadStyle::fill(BLUE));
    scene[above].quads.insert(whole, QuadStyle::fill(RED));
    scene[above].set_clip(Some(Rect::new(8.0, 8.0, 16.0, 16.0).into()));
    stage.sync(&mut scene);

    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(16, 16), RED, "the clip's first pixel");
    assert_eq!(shot.at(47, 47), RED, "and its last");
    assert_eq!(shot.at(15, 15), BLUE, "outside it the layer below shows");
    assert_eq!(shot.at(48, 48), BLUE);

    scene[above].set_clip(None);
    let unclipped = stage.sync(&mut scene);
    expect_upload::<S>(unclipped, SyncStats::default(), "a clip sends nothing");
    assert_eq!(stage.screenshot(WHITE).at(2, 2), RED);
}

pub fn the_clip_stays_put_when_its_layer_moves<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(0.0, 0.0, 16.0, 16.0), QuadStyle::fill(RED));
    scene[layer].set_clip(Some(Rect::new(16.0, 16.0, 32.0, 32.0).into()));
    scene[layer].set_offset([16.0, 16.0]);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(20, 20), RED);
    assert_eq!(shot.at(40, 20), WHITE);

    scene[layer].set_offset([40.0, 16.0]);
    stage.sync(&mut scene);

    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(20, 20), WHITE, "the quad left");
    assert_eq!(shot.at(44, 20), RED, "to where the offset took it");
    assert_eq!(
        shot.at(52, 20),
        WHITE,
        "and the clip cut what went past its edge"
    );
}

pub fn layers_paint_in_the_scene_order_and_leave_when_removed<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let bottom = scene.push_layer();
    let top = scene.push_layer();
    scene[bottom]
        .quads
        .insert(Rect::new(0.0, 0.0, 48.0, 48.0), QuadStyle::fill(RED));
    scene[top]
        .quads
        .insert(Rect::new(32.0, 32.0, 32.0, 32.0), QuadStyle::fill(BLUE));
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(40, 40), BLUE);

    let middle = scene.insert_layer(Some(bottom));
    scene[middle]
        .quads
        .insert(Rect::new(16.0, 16.0, 32.0, 32.0), QuadStyle::fill(GREEN));
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(20, 20), GREEN, "above the layer it was put on");
    assert_eq!(shot.at(40, 40), BLUE, "and below the one made before it");

    scene.remove_layer(top);
    stage.sync(&mut scene);
    assert_eq!(
        stage.screenshot(WHITE).at(40, 40),
        GREEN,
        "the top layer left"
    );

    let again = scene.insert_layer(None);
    scene[again]
        .quads
        .insert(Rect::new(0.0, 0.0, 64.0, 64.0), QuadStyle::fill(BLUE));
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(60, 60), BLUE, "its slot came back under the others");
    assert_eq!(shot.at(40, 40), GREEN);
    assert_eq!(shot.at(4, 4), RED);
}

pub fn layers_that_change_places_cover_each_other_the_other_way<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let [left, right] = [(0.0, RED), (16.0, BLUE)].map(|(x, color)| {
        let layer = scene.push_layer();
        let rect = Rect::new(x, 0.0, 48.0, 64.0);
        scene[layer].quads.insert(rect, QuadStyle::fill(color));
        layer
    });
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(32, 32), BLUE);

    scene.arrange(&[vec![right], vec![left]]);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    assert_eq!([shot.at(32, 32), shot.at(60, 32)], [RED, BLUE]);
}

pub fn a_layer_fades_everything_in_it<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].quads.insert(
        Rect::new(0.0, 0.0, 32.0, 32.0),
        QuadStyle::fill(RED).border(8.0, BLUE),
    );
    scene[layer].set_opacity(0.5);
    stage.sync(&mut scene);

    let half = |channel: u8| (126..=129).contains(&channel);
    let shot = stage.screenshot(WHITE);
    let Rgba([r, g, b, a]) = shot.at(16, 16);
    assert!(
        r == 255 && half(g) && half(b) && a == 255,
        "the fill: ({r}, {g}, {b})"
    );
    let Rgba([r, g, b, _]) = shot.at(3, 16);
    assert!(
        half(r) && half(g) && b == 255,
        "the border, with none of the fill under it: ({r}, {g}, {b})"
    );

    scene[layer].set_opacity(1.0);
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(16, 16), RED);
}

pub fn a_layer_faded_out_costs_no_draw_call<S: TestBackend>() {
    let Some(mut stage) = S::open(32, 32, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let below = scene.push_layer();
    let above = scene.push_layer();
    let most = Rect::new(0.0, 0.0, 32.0, 30.0);
    scene[below].quads.insert(most, QuadStyle::fill(RED));
    scene[above].quads.insert(most, QuadStyle::fill(BLUE));
    scene[above].set_opacity(0.0);

    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    expect_draw_calls::<S>(&shot, 1);
    assert_eq!(shot.at(16, 16), RED);

    scene[above].set_opacity(1.0);
    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);
    expect_draw_calls::<S>(&shot, 2);
    assert_eq!(shot.at(16, 16), BLUE, "back as it was");
}

pub fn a_scaled_layer_grows_around_its_pivot<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(20.0, 20.0, 10.0, 10.0), QuadStyle::fill(RED));
    scene[layer].set_offset([4.0, 0.0]);
    scene[layer].set_transform(Transform::around([29.0, 25.0], 2.0, 0.0));

    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);

    assert_eq!(shot.at(20, 16), RED, "the grown top left");
    assert_eq!(shot.at(38, 34), RED, "the grown bottom right");
    assert_eq!(shot.at(18, 14), WHITE, "outside");
    assert_eq!(shot.at(40, 36), WHITE, "outside");
}

pub fn a_turned_layer_turns_its_quads<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(12.0, 28.0, 40.0, 8.0), QuadStyle::fill(BLUE));
    scene[layer].set_transform(Transform::around(
        [32.0, 32.0],
        1.0,
        std::f32::consts::FRAC_PI_2,
    ));

    stage.sync(&mut scene);
    let shot = stage.screenshot(WHITE);

    assert_eq!(shot.at(32, 14), BLUE, "the bar now stands upright");
    assert_eq!(shot.at(32, 49), BLUE);
    assert_eq!(shot.at(14, 32), WHITE, "where its left end was");
    assert_eq!(shot.at(49, 32), WHITE, "where its right end was");
}
