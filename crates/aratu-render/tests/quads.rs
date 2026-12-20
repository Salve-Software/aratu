//! Desenha cenas pequenas na GPU de verdade e confere os pixels e os bytes enviados.

use aratu_render::{Gpu, OFFSCREEN_FORMAT, Offscreen, QuadRenderer, SyncStats, Viewport};
use aratu_scene::{PAGE_SLOTS, QuadStyle, Rect, Rgba, Scene};

const WHITE: Rgba = Rgba::WHITE;
const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

const RECT_BYTES: u64 = 16;
const STYLE_BYTES: u64 = 16;
const UNIFORM_BYTES: u64 = 32;

struct Stage {
    gpu: Gpu,
    renderer: QuadRenderer,
    target: Offscreen,
    viewport: Viewport,
}

struct Shot {
    pixels: Vec<u8>,
    width: u32,
    draw_calls: u32,
}

impl Shot {
    fn at(&self, x: u32, y: u32) -> Rgba {
        let start = ((y * self.width + x) * 4) as usize;
        Rgba(self.pixels[start..start + 4].try_into().unwrap())
    }
}

impl Stage {
    fn new(width: u32, height: u32, scale: f32) -> Option<Self> {
        let gpu = match Gpu::headless() {
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!("skipping GPU test: {error}");
                return None;
            }
        };
        let renderer = QuadRenderer::new(&gpu, OFFSCREEN_FORMAT);
        let target = Offscreen::new(&gpu, width, height);
        Some(Self {
            gpu,
            renderer,
            target,
            viewport: Viewport {
                width,
                height,
                scale,
            },
        })
    }

    fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        self.renderer.sync(&self.gpu, scene, self.viewport)
    }

    fn shoot(&self) -> Shot {
        let draw_calls = self.renderer.render(&self.gpu, self.target.view(), WHITE);
        Shot {
            pixels: self.target.read(&self.gpu),
            width: self.viewport.width,
            draw_calls,
        }
    }
}

#[test]
fn a_quad_has_a_fill_a_border_and_round_corners() {
    let Some(mut stage) = Stage::new(64, 80, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].insert(
        Rect::new(10.0, 10.0, 40.0, 40.0),
        QuadStyle::fill(RED).radius(10.0).border(2.0, BLUE),
    );

    stage.sync(&mut scene);
    let shot = stage.shoot();

    assert_eq!(shot.draw_calls, 1);
    assert_eq!(shot.at(30, 30), RED, "center");
    assert_eq!(shot.at(30, 13), RED, "just inside the border");
    assert_eq!(shot.at(30, 10), BLUE, "top edge");
    assert_eq!(shot.at(49, 30), BLUE, "right edge");
    assert_eq!(shot.at(2, 2), WHITE, "outside");
    assert_eq!(
        shot.at(11, 11),
        WHITE,
        "inside the bounds, outside the rounded corner"
    );
    assert_eq!(shot.at(30, 60), WHITE, "below");
}

#[test]
fn moving_one_quad_uploads_one_page() {
    let Some(mut stage) = Stage::new(400, 400, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let ids: Vec<_> = (0..10_000)
        .map(|i| {
            let (column, row) = (i % 100, i / 100);
            let rect = Rect::new(column as f32 * 4.0, row as f32 * 4.0, 2.0, 2.0);
            scene[layer].insert(rect, QuadStyle::fill(RED))
        })
        .collect();

    let first = stage.sync(&mut scene);
    assert_eq!(
        first.bytes,
        10_000 * (RECT_BYTES + STYLE_BYTES) + UNIFORM_BYTES
    );
    assert_eq!(first.writes, 3, "each column once, plus the layer uniform");
    assert_eq!(
        stage.sync(&mut scene),
        SyncStats::default(),
        "nothing changed"
    );

    scene[layer].set_position(ids[5_000], 2.0, 200.0);
    let moved = stage.sync(&mut scene);
    assert_eq!(
        moved,
        SyncStats {
            bytes: PAGE_SLOTS as u64 * RECT_BYTES,
            writes: 1
        }
    );

    let shot = stage.shoot();
    assert_eq!(shot.draw_calls, 1, "ten thousand quads, one draw call");
    assert_eq!(shot.at(0, 200), WHITE, "where it was");
    assert_eq!(shot.at(2, 200), RED, "where it is");
    assert_eq!(shot.at(4, 200), RED, "its neighbour did not move");
}

#[test]
fn moving_a_layer_uploads_only_its_uniform() {
    let Some(mut stage) = Stage::new(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].insert(Rect::new(0.0, 0.0, 10.0, 10.0), QuadStyle::fill(RED));
    stage.sync(&mut scene);
    assert_eq!(stage.shoot().at(5, 5), RED);

    scene[layer].set_offset([20.0, 30.0]);
    assert_eq!(
        stage.sync(&mut scene),
        SyncStats {
            bytes: UNIFORM_BYTES,
            writes: 1
        }
    );

    let shot = stage.shoot();
    assert_eq!(shot.at(5, 5), WHITE);
    assert_eq!(shot.at(25, 35), RED);
}

#[test]
fn a_removed_quad_leaves_nothing_behind() {
    let Some(mut stage) = Stage::new(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let gone = scene[layer].insert(Rect::new(10.0, 10.0, 20.0, 20.0), QuadStyle::fill(RED));
    scene[layer].insert(Rect::new(40.0, 10.0, 20.0, 20.0), QuadStyle::fill(BLUE));
    stage.sync(&mut scene);

    scene[layer].remove(gone);
    assert_eq!(
        stage.sync(&mut scene),
        SyncStats {
            bytes: 2 * RECT_BYTES,
            writes: 1
        }
    );

    let shot = stage.shoot();
    for (x, y) in [(20, 20), (10, 10), (0, 0), (63, 63)] {
        assert_eq!(shot.at(x, y), WHITE, "({x}, {y})");
    }
    assert_eq!(shot.at(50, 20), BLUE);
}

#[test]
fn later_slots_and_later_layers_paint_on_top() {
    let Some(mut stage) = Stage::new(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let below = scene.push_layer();
    let above = scene.push_layer();
    scene[below].insert(Rect::new(0.0, 0.0, 30.0, 30.0), QuadStyle::fill(RED));
    scene[below].insert(Rect::new(10.0, 10.0, 30.0, 30.0), QuadStyle::fill(BLUE));
    scene[above].insert(
        Rect::new(20.0, 20.0, 30.0, 30.0),
        QuadStyle::fill(Rgba::BLACK),
    );

    stage.sync(&mut scene);
    let shot = stage.shoot();

    assert_eq!(shot.draw_calls, 2);
    assert_eq!(shot.at(5, 5), RED);
    assert_eq!(
        shot.at(15, 15),
        BLUE,
        "the later slot covers the earlier one"
    );
    assert_eq!(shot.at(25, 25), Rgba::BLACK, "the upper layer covers both");
}

#[test]
fn logical_pixels_scale_with_the_display() {
    let Some(mut stage) = Stage::new(128, 128, 2.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].insert(Rect::new(10.0, 10.0, 40.0, 40.0), QuadStyle::fill(RED));

    stage.sync(&mut scene);
    let shot = stage.shoot();

    assert_eq!(shot.at(18, 18), WHITE);
    assert_eq!(
        shot.at(20, 20),
        RED,
        "the edge lands on a device pixel boundary"
    );
    assert_eq!(shot.at(99, 99), RED);
    assert_eq!(shot.at(100, 100), WHITE);
}

#[test]
fn a_translucent_fill_blends_with_what_is_below() {
    let Some(mut stage) = Stage::new(16, 16, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].insert(
        Rect::new(0.0, 0.0, 16.0, 16.0),
        QuadStyle::fill(Rgba::new(255, 0, 0, 128)),
    );

    stage.sync(&mut scene);
    let Rgba([r, g, b, a]) = stage.shoot().at(8, 8);

    assert_eq!((r, a), (255, 255));
    assert!(
        (126..=128).contains(&g) && (126..=128).contains(&b),
        "got ({g}, {b})"
    );
}

#[test]
fn a_layer_that_outgrows_its_buffers_is_rebuilt() {
    let Some(mut stage) = Stage::new(64, 64, 1.0) else {
        return;
    };
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    scene[layer].insert(Rect::new(0.0, 0.0, 8.0, 8.0), QuadStyle::fill(RED));
    stage.sync(&mut scene);

    for _ in 0..3_000 {
        scene[layer].insert(Rect::new(-50.0, -50.0, 8.0, 8.0), QuadStyle::fill(BLUE));
    }
    scene[layer].insert(Rect::new(40.0, 40.0, 8.0, 8.0), QuadStyle::fill(BLUE));

    let grown = stage.sync(&mut scene);
    assert_eq!(
        grown.bytes,
        3_002 * (RECT_BYTES + STYLE_BYTES) + UNIFORM_BYTES
    );

    let shot = stage.shoot();
    assert_eq!(
        shot.at(4, 4),
        RED,
        "the quad from before the rebuild survives"
    );
    assert_eq!(shot.at(44, 44), BLUE);
    assert_eq!(shot.at(20, 20), WHITE);
}
