//! A screen is large enough for several threads, and a strip of it is not.

use aratu_raster::{Area, Bitmap, Part, Raster};
use aratu_render::Viewport;
use aratu_scene::{QuadStyle, Rect, Rgba, Scene};

const SIZE: [u32; 2] = [900, 1500];
const STRIP_ROWS: u32 = 100;

fn busy_scene() -> Scene {
    let mut scene = Scene::new();
    let cards = scene.push_layer();
    let style = |shade: u32| {
        let color = Rgba::rgb((shade * 37 % 256) as u8, (shade * 91 % 256) as u8, 180);
        let style = QuadStyle::fill(color).radius(9.0);
        style.border(1.5, Rgba::BLACK)
    };
    for at in 0..300 {
        let (x, y) = (at % 12 * 73, at / 12 * 61);
        let rect = Rect::new(x as f32 + 6.3, y as f32 + 4.6, 60.0, 47.0);
        let shadow = QuadStyle::shadow(Rgba::new(0, 0, 0, 90), 8.0).radius(9.0);
        scene[cards].quads.insert(rect, shadow);
        scene[cards].quads.insert(rect, style(at));
    }
    let veil = scene.push_layer();
    for y in [200.0, 420.0] {
        let rect = Rect::new(100.0, y, 700.0, 600.0);
        scene[veil].quads.insert(rect, style(y as u32));
    }
    scene[veil].set_opacity(0.4);
    scene
}

#[test]
fn a_screen_drawn_by_several_threads_is_as_one_would_draw_it() {
    let [width, height] = SIZE;
    let viewport = Viewport {
        width,
        height,
        scale: 1.0,
    };
    let mut raster = Raster::default();
    raster.sync(&mut busy_scene(), viewport);
    let mut whole = Bitmap::new(width, height);
    raster.draw(&mut whole, Rgba::WHITE);

    let layers: Vec<_> = raster.layers().collect();
    let row_bytes = width as usize * 4;
    for (top, drawn) in (0..height)
        .step_by(STRIP_ROWS as usize)
        .zip(whole.as_bytes().chunks(row_bytes * STRIP_ROWS as usize))
    {
        let corner = [0, top as i32];
        let part = Part {
            layers: &layers,
            over: None,
            clear: Rgba::WHITE,
            corner,
            area: Area::new(corner, [width, STRIP_ROWS]),
        };
        let mut strip = Bitmap::new(width, STRIP_ROWS);
        raster.draw_parts([(&mut strip, &part)]);
        assert!(drawn == strip.as_bytes(), "the rows from {top} differ");
    }
}
