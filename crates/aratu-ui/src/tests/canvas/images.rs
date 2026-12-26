use aratu_scene::{Image, Scene};

use super::texts::{drawn, most_apart, show};
use super::{BLUE, NOTHING, RED};
use crate::canvas::{Canvas, Path, canvas};
use crate::host::flush;
use crate::{Fit, Rect, Rgba, column, image, images, mount, signal};

const GREEN: Rgba = Rgba::rgb(0, 255, 0);

fn of_colors(size: [u32; 2], color: impl Fn(u32, u32) -> Rgba) -> Image {
    let color = &color;
    let texels = (0..size[1]).flat_map(|y| (0..size[0]).flat_map(move |x| color(x, y).0));
    Image::new(size[0], size[1], texels.collect::<Vec<u8>>()).expect("an image")
}

// Red at the left, blue at the right and green in the last row.
fn flag() -> Image {
    of_colors([4, 3], |x, y| match (x, y) {
        (_, 2) => GREEN,
        (0 | 1, _) => RED,
        _ => BLUE,
    })
}

fn at(picture: &Image, [x, y]: [f32; 2], scale: f32) -> [u8; 4] {
    let [column, row] = [x, y].map(|side| (side * scale) as usize);
    let texel = (row * picture.width() as usize + column) * 4;
    let pixels = picture.pixels();
    pixels[texel..][..4].try_into().expect("four channels")
}

#[test]
fn an_image_goes_into_its_rectangle_whole_or_a_part_of_it() {
    let flag = flag();
    let picture = drawn(2.0, move |canvas| {
        canvas.image(&flag, Rect::new(10.0, 5.0, 80.0, 30.0));
        canvas.image_part(&flag, [2, 0, 2, 2], Rect::new(100.0, 5.0, 20.0, 40.0));
    });
    let places = [
        [12.0, 7.0],
        [88.0, 7.0],
        [50.0, 33.0],
        [9.5, 7.0],
        [50.0, 35.5],
    ];
    let colors = places.map(|place| at(&picture, place, 2.0));
    assert_eq!(colors, [RED.0, BLUE.0, GREEN.0, NOTHING, NOTHING]);
    let places = [[100.0, 5.0], [119.5, 44.5], [120.5, 44.5]];
    let colors = places.map(|place| at(&picture, place, 2.0));
    assert_eq!(colors, [BLUE.0, BLUE.0, NOTHING]);
}

#[test]
fn an_image_at_its_own_size_has_the_pixels_of_one_in_an_element() {
    let noise = |at: u32| (at * 7919 % 256) as u8;
    let photo = of_colors([60, 40], |x, y| {
        let at = y * 60 + x;
        Rgba::rgb(noise(at), noise(at + 1), noise(at + 2))
    });
    for scale in [1.0, 2.0] {
        let (own, of_element) = (photo.clone(), photo.clone());
        let size = [60.0 / scale, 40.0 / scale];
        let place = Rect::new(7.2, 3.3, size[0], size[1]);
        let mut element = show(scale, move || {
            let photo = image(of_element).fit(Fit::Fill).size(size[0], size[1]);
            let around = crate::Insets {
                left: 7.2,
                top: 3.3,
                ..crate::Insets::all(0.0)
            };
            let page = column().fill().align(crate::Align::Start);
            page.padding_edges(around).child(photo)
        });
        let own = drawn(scale, move |canvas| canvas.image(&own, place));
        assert_eq!(most_apart(&own, &element.picture()), 0, "at {scale}");
    }
}

#[test]
fn an_image_is_cut_and_faded_as_a_path_is() {
    let picture = drawn(1.0, |canvas| {
        let red = images::blank([1, 1], RED);
        canvas.clip(&Path::circle([20.0, 20.0], 10.0), |canvas| {
            canvas.image(&red, Rect::new(0.0, 0.0, 40.0, 40.0));
        });
        let place = Rect::new(60.0, 0.0, 20.0, 20.0);
        canvas.fade(0.5, |canvas| canvas.image(&red, place));
    });
    let [middle, corner] = [[20.0, 20.0], [11.0, 11.0]].map(|place| at(&picture, place, 1.0));
    assert_eq!((middle, corner), (RED.0, NOTHING));
    let [red, green, ..] = at(&picture, [70.0, 10.0], 1.0);
    assert!(red == 255 && green.abs_diff(127) <= 1, "{green}");
}

#[test]
fn only_what_moved_over_an_image_is_painted_again() {
    let place = signal(20.0);
    let photo = flag();
    let map = canvas(move |canvas| {
        canvas.image(&photo, Rect::new(0.0, 0.0, 200.0, 80.0));
        canvas.fill(&Path::circle([place.get(), 20.0], 4.0), Rgba::WHITE);
    });
    let mut scene = Scene::new();
    mount(&mut scene, map.size(200.0, 80.0), 200.0, 80.0, 1.0);
    let mut move_to = |to: f32| {
        place.set(to);
        flush::flush(&mut scene, 200.0, 80.0, 1.0);
        scene.images.take_updates()
    };
    drop(move_to(21.0));
    for to in [23.0, 26.0, 20.0] {
        let updates = move_to(to);
        let [(_, region)] = updates[..] else {
            panic!("{updates:?}");
        };
        assert!(region.width <= 15 && region.height == 8, "{region:?}");
    }
}

#[test]
fn an_image_far_larger_than_the_canvas_shows_the_part_that_is_there() {
    let photo = of_colors([200, 100], |x, y| Rgba::rgb(x as u8, y as u8, 0));
    for side in [2_000.0, 200_000.0] {
        let photo = photo.clone();
        let texel = [side / 200.0, side / 200.0];
        let corner = [120.5, 30.5].map(|at| at * texel[0]);
        let mut app = show(1.0, move || {
            let place = Rect::new(-corner[0], -corner[1], side, side / 2.0);
            canvas(move |canvas| canvas.image(&photo, place)).fill()
        });
        let [red, green, ..] = at(&app.picture(), [0.0, 0.0], 1.0);
        assert!(
            red.abs_diff(120) <= 1 && green.abs_diff(30) <= 1,
            "{red}, {green}"
        );
        assert_eq!(app.scene().images.bytes(), 200 * 80 * 4);
    }
}

#[test]
fn an_image_that_slides_out_of_sight_looks_as_if_it_were_drawn_there() {
    let place = signal(0.0);
    let draw = |canvas: &mut Canvas, photo: &Image, x: f32| {
        canvas.image(photo, Rect::new(x, 10.0, 90.0, 60.0));
        canvas.image(photo, Rect::new(20.0, x / 2.0, 150.0, 110.0));
    };
    let photo = of_colors([37, 23], |x, y| Rgba::rgb(x as u8 * 6, y as u8 * 9, 90));
    let moving = photo.clone();
    let mut app = show(2.0, move || {
        canvas(move |canvas| draw(canvas, &moving, place.get())).fill()
    });
    let places = [5.0, -40.0, -95.0, 150.3, 220.0, 3.0];
    let pictures = places.map(|to| {
        place.set(to);
        app.advance(0.01);
        app.picture()
    });
    for (to, picture) in places.into_iter().zip(pictures) {
        let photo = photo.clone();
        let anew = drawn(2.0, move |canvas| draw(canvas, &photo, to));
        assert!(most_apart(&picture, &anew) <= 1, "at {to}");
    }
}

#[test]
fn an_image_with_no_room_or_no_pixels_draws_nothing() {
    let flag = flag();
    let picture = drawn(1.0, move |canvas| {
        let zero = canvas.size()[0] - 200.0;
        let (none, endless) = (zero / zero, 1.0 / zero);
        for value in [zero, none, -endless, -30.0, 0.2] {
            canvas.image(&flag, Rect::new(10.0, 10.0, value, 20.0));
            canvas.image(&flag, Rect::new(10.0, 10.0, 20.0, value));
        }
        for value in [none, endless, -endless, -90.0, 5_000.0] {
            canvas.image(&flag, Rect::new(value, 81.0, 20.0, 20.0));
        }
        let place = Rect::new(10.0, 10.0, 20.0, 20.0);
        canvas.image_part(&flag, [4, 0, 9, 9], place);
        canvas.image_part(&flag, [0, 0, 0, 1], place);
    });
    let is_white = |texel: &[u8]| *texel == NOTHING;
    assert!(picture.pixels().chunks_exact(4).all(is_white));
    let endless = drawn(1.0, |canvas| {
        let zero = canvas.size()[0] - 200.0;
        let red = images::blank([1, 1], RED);
        canvas.image(&red, Rect::new(0.0, 0.0, 1.0 / zero, 1e30));
    });
    assert_eq!(at(&endless, [199.0, 79.0], 1.0), RED.0);
}
