//! A snapshot draws the scene as it was, whatever happens to it later.

use std::sync::Arc;

use aratu_raster::{Area, Bitmap, Part, Raster};
use aratu_render::Viewport;
use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};

const SIDE: u32 = 200;
const VIEWPORT: Viewport = Viewport {
    width: SIDE,
    height: SIDE,
    scale: 1.0,
};

fn drawn(raster: &mut Raster) -> Vec<u8> {
    let layers: Vec<_> = raster.layers().collect();
    let part = Part {
        layers: &layers,
        over: None,
        clear: Rgba::WHITE,
        corner: [0, 0],
        area: Area::new([0, 0], [SIDE, SIDE]),
    };
    let mut bitmap = Bitmap::new(SIDE, SIDE);
    raster.draw_parts([(&mut bitmap, &part)]);
    bitmap.as_bytes().to_vec()
}

fn scene_of_boxes() -> (Scene, LayerId, Vec<QuadId>) {
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let add = |at: u8| {
        let [x, y] = [at % 10, at / 10].map(|step| f32::from(step) * 20.0);
        let style = QuadStyle::fill(Rgba::rgb(2 * at, 90, 140)).radius(4.0);
        let rect = Rect::new(x, y, 15.0, 15.0);
        scene[layer].quads.insert(rect, style)
    };
    let quads = (0..90).map(add).collect();
    (scene, layer, quads)
}

#[test]
fn a_snapshot_stays_as_it_was_while_the_scene_changes() {
    let (mut scene, layer, quads) = scene_of_boxes();
    let changes: [fn(&mut Scene, LayerId, &[QuadId]); 4] = [
        |scene, layer, quads| {
            let red = QuadStyle::fill(Rgba::rgb(255, 0, 0));
            scene[layer].quads.set_style(quads[7], red);
        },
        |scene, layer, quads| {
            let whole = Rect::new(0.0, 0.0, 200.0, 200.0);
            scene[layer].quads.set_rect(quads[80], whole);
        },
        |scene, layer, quads| {
            for quad in &quads[10..] {
                scene[layer].quads.remove(*quad);
            }
        },
        |scene, layer, _| scene.remove_layer(layer),
    ];
    let mut raster = Raster::default();
    raster.sync(&mut scene, VIEWPORT);
    for change in changes {
        let (before, mut snapshot) = (drawn(&mut raster), raster.snapshot());
        change(&mut scene, layer, &quads);
        raster.sync(&mut scene, VIEWPORT);
        assert!(drawn(&mut snapshot) == before, "it changed too");
        assert!(drawn(&mut raster) != before, "nothing was changed");
    }
}

#[test]
fn a_layer_that_only_moves_keeps_its_content_shared() {
    let (mut scene, layer, _) = scene_of_boxes();
    let mut raster = Raster::default();
    raster.sync(&mut scene, VIEWPORT);
    let snapshot = raster.snapshot();
    scene[layer].set_offset([0.0, -12.0]);
    raster.sync(&mut scene, VIEWPORT);
    let [here, there] = [&raster, &snapshot].map(|raster| &raster.scene().layer(0).quads);
    assert!(Arc::ptr_eq(here, there));
}
