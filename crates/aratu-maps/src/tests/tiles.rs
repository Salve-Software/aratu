use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use std::time::Duration;

use aratu_ui::images::{Format, blank, encode};
use aratu_ui::net::{Request, Response, respond_after};
use aratu_ui::{Headless, Rgba};

use super::*;

#[test]
fn a_map_shows_its_tiles() {
    let (mut app, camera) = open(colored);
    app.settle();
    app.save_picture("target/pictures/map.png")
        .expect("a picture");
    let picture = app.picture();
    let pixels = picture.pixels();
    let sea = pixels.chunks_exact(4).filter(|pixel| **pixel == SEA.0);
    assert_eq!(sea.count(), 0, "all of it has tiles");
    assert!((camera.place().latitude - harbor().latitude).abs() < 1e-9);
}

#[test]
fn nothing_shows_between_two_tiles() {
    const LAND: Rgba = Rgba::rgb(230, 220, 200);
    let image = |tile: Tile| blank([8, 8], if tile.z == 13 { LAND } else { Rgba::BLACK });
    let (mut app, camera) = open(move || Tiles::new(move |tile| image(tile).into()));
    for turn in 0..60 {
        let turn = f64::from(turn);
        camera.set(harbor(), 12.51 + 0.016 * turn);
        camera.look.update(|look| look.bearing = 0.11 * turn);
        app.settle();
        assert_eq!(pixels_other_than(&mut app, LAND), 0, "after {turn}");
    }
}

#[test]
fn a_map_at_rest_shows_the_pixels_of_its_tiles_as_they_are() {
    let checkered = || {
        let texels = (0..768 * 768).flat_map(|at: u32| {
            let is_dark = (at % 768 + at / 768).is_multiple_of(2);
            [if is_dark { 0 } else { 255 }; 3].into_iter().chain([255])
        });
        let image = aratu_ui::Image::new(768, 768, texels.collect::<Vec<u8>>()).expect("a tile");
        Tiles::new(move |_| image.clone().into())
    };
    let mut app = Headless::new(393.0, 701.0, 3.0, move || {
        column()
            .fill()
            .child(map(checkered(), MapCamera::new(harbor(), 13.0)))
    });
    app.settle();
    app.drag([200.0, 500.0], [171.3, 412.7], 0.4);
    app.settle();
    let picture = app.picture();
    let pixels = picture.pixels();
    let is_sharp = |pixel: &[u8]| pixel[0] == 0 || pixel[0] == 255;
    let rough = pixels
        .chunks_exact(4)
        .filter(|pixel| !is_sharp(pixel))
        .count();
    assert_eq!(rough, 0, "of {}", pixels.len() / 4);
}

fn tile_of(request: &Request) -> Tile {
    let numbers = request.url.trim_end_matches(".png").rsplit('/');
    let numbers: Vec<u32> = numbers
        .take(3)
        .filter_map(|part| part.parse().ok())
        .collect();
    let [y, x, z] = numbers[..] else {
        panic!("{}", request.url)
    };
    Tile { z: z as u8, x, y }
}

fn serve(delay: Duration) -> Rc<RefCell<Vec<Tile>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let asks = Rc::clone(&asked);
    respond_after(delay, move |request| {
        let tile = tile_of(request);
        asks.borrow_mut().push(tile);
        let image = encode(&blank([8, 8], color_of(tile)), Format::Png);
        Ok(Response {
            status: 200,
            body: image.expect("a tile"),
            ..Response::default()
        })
    });
    asked
}

fn served() -> Tiles {
    Tiles::url("https://tiles.example/{z}/{x}/{y}.png")
}

#[test]
fn there_is_no_hole_while_tiles_are_on_their_way() {
    let asked = serve(Duration::from_millis(400));
    let (mut app, camera) = open(served);
    app.settle();
    assert_eq!(pixels_other_than(&mut app, SEA), 780 * 1400);
    let at_first = asked.borrow().len();
    assert!(
        (12..=24).contains(&at_first),
        "{at_first} tiles for a screen"
    );
    let has_hole = |app: &mut Headless| {
        let picture = app.picture();
        let pixels = picture.pixels();
        pixels.chunks_exact(4).any(|pixel| *pixel == SEA.0)
    };
    app.drag([350.0, 650.0], [40.0, 60.0], 0.12);
    for _ in 0..40 {
        app.advance(0.03);
        assert!(!has_hole(&mut app), "at {:?}", camera.place());
    }
    camera.go_to(camera.place(), 15.0);
    for _ in 0..40 {
        app.advance(0.03);
        assert!(!has_hole(&mut app), "at {}", camera.zoom());
    }
    camera.go_to(camera.place(), 12.0);
    for _ in 0..40 {
        app.advance(0.03);
        assert!(!has_hole(&mut app), "at {}", camera.zoom());
    }
    let asked = asked.borrow();
    let mut once: Vec<_> = asked.iter().map(|tile| (tile.z, tile.x, tile.y)).collect();
    once.sort_unstable();
    println!("asked for {} tiles, {at_first} at first", asked.len());
    for z in 0..20 {
        let of = asked.iter().filter(|tile| tile.z == z).count();
        if of > 0 {
            println!("  {of} of zoom {z}");
        }
    }
}

#[test]
fn no_tile_is_asked_for_twice() {
    let asked = serve(Duration::from_millis(100));
    let (mut app, camera) = open(served);
    app.settle();
    for zoom in [13.4, 14.0, 14.6, 13.0, 13.45, 13.0] {
        camera.go_to(harbor(), zoom);
        app.settle();
        app.advance(0.5);
    }
    for (from, to) in [(500.0, 200.0), (200.0, 500.0)] {
        app.drag([200.0, from], [200.0, to], 0.3);
        app.settle();
    }
    let tiles = asked.borrow();
    let once: HashSet<_> = tiles.iter().map(|tile| (tile.z, tile.x, tile.y)).collect();
    assert_eq!(tiles.len(), once.len());
}
