//! A mask drawn in two parts: all that is seen through it, and what is behind it over that.

use aratu_raster::{Area, Bitmap, Part, Raster};
use aratu_render::Viewport;
use aratu_scene::{LayerId, MaskPart, Masking, Placement, QuadStyle, Rect, Rgba, Scene, Transform};

const SIDE: u32 = 60;
const PAGE: Rgba = Rgba::rgb(240, 200, 90);

struct Masked {
    scene: Scene,
    shape: LayerId,
}

fn layer(scene: &mut Scene, boxes: &[(Rect, QuadStyle)]) -> LayerId {
    let layer = scene.push_layer();
    for (rect, style) in boxes {
        scene[layer].quads.insert(*rect, *style);
    }
    layer
}

fn bar(y: f32, h: f32) -> Rect {
    Rect::new(0.0, y, SIDE as f32, h)
}

fn masked(of_shape: &[(Rect, QuadStyle)]) -> Masked {
    let mut scene = Scene::new();
    let whole = bar(0.0, SIDE as f32);
    layer(&mut scene, &[(bar(5.0, 9.0), QuadStyle::fill(Rgba::BLACK))]);
    let shape = layer(&mut scene, of_shape);
    let stripes = [0, 1, 2, 3, 4].map(|at| {
        let color = Rgba::new(40 * at, 90, 200, 255 - 30 * at);
        (bar(12.0 * f32::from(at), 9.0), QuadStyle::fill(color))
    });
    let content = layer(&mut scene, &stripes);
    for (layer, is_shape) in [(shape, true), (content, false)] {
        let within = Some(MaskPart {
            base: shape,
            is_shape,
        });
        let around = None;
        scene.set_masking(layer, Masking { within, around });
        scene[layer].set_clip(Some(whole.into()));
    }
    Masked { scene, shape }
}

fn soft_ends() -> Vec<(Rect, QuadStyle)> {
    let fade = |from, to| QuadStyle::gradient(from, to, 0.0);
    let (none, black) = (Rgba::TRANSPARENT, Rgba::BLACK);
    let middle = QuadStyle::fill(black);
    vec![
        (bar(0.0, 14.0), fade(black, none)),
        (bar(14.0, 30.0), middle),
        (bar(44.0, 16.0), fade(none, black)),
    ]
}

struct Drawing {
    raster: Raster,
    layers: Vec<(u32, Placement)>,
    is_shape: Vec<bool>,
}

fn drawing(Masked { mut scene, shape }: Masked) -> Drawing {
    let mut raster = Raster::default();
    let viewport = Viewport {
        width: SIDE,
        height: SIDE,
        scale: 1.0,
    };
    raster.sync(&mut scene, viewport);
    let layers: Vec<_> = raster.layers().collect();
    let is_shape = |(index, _): &(u32, Placement)| *index == shape.index() as u32;
    let is_shape = layers.iter().map(is_shape).collect();
    Drawing {
        raster,
        layers,
        is_shape,
    }
}

impl Drawing {
    fn draw(&mut self, layers: &[(u32, Placement)], clear: Rgba, over: Option<LayerId>) -> Vec<u8> {
        let mut bitmap = Bitmap::new(SIDE, SIDE);
        let part = Part {
            layers,
            clear,
            over,
            corner: [0, 0],
            area: Area::new([0, 0], [SIDE; 2]),
        };
        self.raster.draw_parts([(&mut bitmap, &part)]);
        bitmap.as_bytes().to_vec()
    }
}

fn composed(below: &[u8], above: &[u8]) -> Vec<u8> {
    let pixels = below.chunks_exact(4).zip(above.chunks_exact(4));
    let over = |(below, above): (&[u8], &[u8])| -> Vec<u8> {
        let through = 255 - u32::from(above[3]);
        let mixed = |(below, above): (&u8, &u8)| {
            (u32::from(*above) + (u32::from(*below) * through + 127) / 255) as u8
        };
        below.iter().zip(above).map(mixed).collect()
    };
    pixels.flat_map(over).collect()
}

fn expect_alike(one: &[u8], other: &[u8], what: &str) {
    let mut pairs = one.iter().zip(other);
    let is_far = |(one, other): &(&u8, &u8)| one.abs_diff(**other) > 2;
    if let Some(at) = pairs.position(|pair| is_far(&pair)) {
        let (x, y) = (at / 4 % SIDE as usize, at / 4 / SIDE as usize);
        panic!("{what}: {} for {} at {x}, {y}", one[at], other[at]);
    }
}

#[test]
fn what_is_behind_over_all_of_the_content_is_as_the_mask() {
    let half = QuadStyle::fill(Rgba::new(0, 0, 0, 100));
    let round = QuadStyle::fill(Rgba::BLACK).radius(20.0);
    let shapes = [
        ("soft ends", soft_ends()),
        ("half of all", vec![(bar(0.0, 60.0), half)]),
        ("a part of it", vec![(bar(20.0, 15.0), round)]),
        ("nothing", Vec::new()),
    ];
    for (what, of_shape) in shapes {
        let masked = masked(&of_shape);
        let shape = masked.shape;
        let mut drawing = drawing(masked);
        let all = drawing.layers.clone();
        let expected = drawing.draw(&all, PAGE, None);

        let pairs = || all.iter().zip(drawing.is_shape.clone());
        let but_the_shape: Vec<_> = pairs().filter(|(_, is_shape)| !is_shape).collect();
        let whole: Vec<_> = but_the_shape.iter().map(|(layer, _)| **layer).collect();
        let below = drawing.draw(&whole, PAGE, None);
        let above = drawing.draw(&all[..2], PAGE, Some(shape));
        expect_alike(&composed(&below, &above), &expected, what);
        let is_masked = expected != below;
        assert!(is_masked, "{what}: the mask changes something");
    }
}

#[test]
fn the_largest_opaque_box_of_a_shape_is_found() {
    let masked = masked(&soft_ends());
    let shape = masked.shape;
    let Drawing { raster, layers, .. } = drawing(masked);
    let opaque =
        |layers: &[(u32, Placement)], area: &Area| raster.opaque_part_of_mask(shape, layers, area);
    let whole = Area::new([0, 0], [SIDE; 2]);
    assert_eq!(opaque(&layers, &whole), Area::new([0, 14], [SIDE, 30]));
    let top = Area::new([0, 0], [30, 10]);
    assert!(opaque(&layers, &top).is_empty());

    let [aside, faded, turned] = [
        Placement {
            offset: [3.0, 5.0],
            ..Placement::default()
        },
        Placement {
            opacity: 0.9,
            ..Placement::default()
        },
        Placement {
            transform: Transform::around([30.0, 30.0], 1.0, 0.3),
            ..Placement::default()
        },
    ]
    .map(|place| opaque(&[(shape.index() as u32, place)], &whole));
    assert_eq!(aside, Area::new([3, 19], [SIDE - 3, 30]));
    assert!(faded.is_empty() && turned.is_empty());
}
