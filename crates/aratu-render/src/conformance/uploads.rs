use aratu_scene::{PAGE_SLOTS, QuadStyle, Rect, Scene, Transform};

use super::{
    BLUE, RECT_BYTES, RED, STYLE_BYTES, TestBackend, WHITE, expect_bytes, expect_draw_calls,
    expect_upload,
};
use crate::{MAX_QUADS_PER_DRAW, SyncStats};

pub fn moving_one_quad_uploads_one_page<S: TestBackend>() {
    let Some(mut stage) = S::open(400, 400, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let ids: Vec<_> = (0..10_000)
        .map(|index| {
            let (column, row) = (index % 100, index / 100);
            let rect = Rect::new(column as f32 * 4.0, row as f32 * 4.0, 2.0, 2.0);
            scene[layer].quads.insert(rect, QuadStyle::fill(RED))
        })
        .collect();

    let first = stage.sync(&mut scene);
    let everything = SyncStats {
        bytes: 10_000 * (RECT_BYTES + STYLE_BYTES),
        writes: 2,
    };
    expect_upload::<S>(first, everything, "each column once");
    let idle = stage.sync(&mut scene);
    assert_eq!(idle, SyncStats::default(), "no change");

    scene[layer].quads.set_position(ids[5_000], 2.0, 200.0);
    let moved = stage.sync(&mut scene);
    let one_page = SyncStats {
        bytes: PAGE_SLOTS as u64 * RECT_BYTES,
        writes: 1,
    };
    expect_upload::<S>(moved, one_page, "one page of rects");

    let shot = stage.screenshot(WHITE);
    expect_draw_calls::<S>(&shot, 10_000_u32.div_ceil(MAX_QUADS_PER_DRAW));
    assert_eq!(shot.at(0, 200), WHITE, "where it was");
    assert_eq!(shot.at(2, 200), RED, "where it is");
    assert_eq!(shot.at(4, 200), RED, "its neighbour did not move");
}

pub fn moving_a_layer_uploads_no_slot<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(0.0, 0.0, 10.0, 10.0), QuadStyle::fill(RED));
    stage.sync(&mut scene);
    assert_eq!(stage.screenshot(WHITE).at(5, 5), RED);

    scene[layer].set_offset([20.0, 30.0]);
    let moved = stage.sync(&mut scene);
    expect_upload::<S>(moved, SyncStats::default(), "its place alone");

    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(5, 5), WHITE);
    assert_eq!(shot.at(25, 35), RED);
}

pub fn a_layer_that_outgrows_its_buffers_is_rebuilt<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer]
        .quads
        .insert(Rect::new(0.0, 0.0, 8.0, 8.0), QuadStyle::fill(RED));
    stage.sync(&mut scene);

    for _ in 0..3_000 {
        scene[layer]
            .quads
            .insert(Rect::new(-50.0, -50.0, 8.0, 8.0), QuadStyle::fill(BLUE));
    }
    scene[layer]
        .quads
        .insert(Rect::new(40.0, 40.0, 8.0, 8.0), QuadStyle::fill(BLUE));

    let grown = stage.sync(&mut scene);
    expect_bytes::<S>(grown, 3_002 * (RECT_BYTES + STYLE_BYTES), "both columns");

    let shot = stage.screenshot(WHITE);
    assert_eq!(shot.at(4, 4), RED, "the quad from before the rebuild");
    assert_eq!(shot.at(44, 44), BLUE);
    assert_eq!(shot.at(20, 20), WHITE);
}

pub fn a_transform_uploads_no_slot<S: TestBackend>() {
    let Some(mut stage) = S::open(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    for x in 0..8 {
        scene[layer].quads.insert(
            Rect::new(x as f32 * 8.0, 0.0, 6.0, 6.0),
            QuadStyle::fill(RED),
        );
    }
    stage.sync(&mut scene);

    scene[layer].set_transform(Transform::around([32.0, 32.0], 0.5, 0.0));
    let turned = stage.sync(&mut scene);

    expect_upload::<S>(turned, SyncStats::default(), "its place alone");
}
