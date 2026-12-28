mod camera;
mod clusters;
mod drawings;
mod hands;
mod pins;
mod tiles;
mod whole;

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::images::blank;
use aratu_ui::{Headless, Rgba};

use super::*;

const SEA: Rgba = Rgba::rgb(120, 170, 210);

fn harbor() -> Place {
    Place::new(-27.5954, -48.5480)
}

fn color_of(tile: Tile) -> Rgba {
    let part = |by: u32| (60 + by * 37 % 160) as u8;
    Rgba::rgb(part(tile.x), part(tile.y), part(u32::from(tile.z)))
}

fn colored() -> Tiles {
    Tiles::new(|tile| blank([8, 8], color_of(tile)).into())
}

fn open(tiles: impl FnOnce() -> Tiles + 'static) -> (Headless, MapCamera) {
    open_with(tiles, |map| map)
}

fn open_with(
    tiles: impl FnOnce() -> Tiles + 'static,
    with: impl FnOnce(Map) -> Map + 'static,
) -> (Headless, MapCamera) {
    let camera = Rc::new(RefCell::new(None));
    let made = Rc::clone(&camera);
    let app = Headless::new(390.0, 700.0, 2.0, move || {
        let camera = MapCamera::new(harbor(), 13.0);
        made.replace(Some(camera));
        let map = with(map(tiles(), camera));
        column().fill().background(SEA).child(map)
    });
    let camera = camera.take().expect("a camera");
    (app, camera)
}

fn pixels_other_than(app: &mut Headless, color: Rgba) -> usize {
    let picture = app.picture();
    let pixels = picture.pixels();
    pixels
        .chunks_exact(4)
        .filter(|pixel| **pixel != color.0)
        .count()
}

fn near(one: Place, other: Place, meters: f64) -> bool {
    one.distance_to(other) < meters
}
