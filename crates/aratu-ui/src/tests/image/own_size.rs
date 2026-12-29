//! Images that are not scaled, in the middle of their box.

use std::time::{Duration, Instant};

use aratu_scene::{Image, Rect, Scene};

use super::{clip_around, pictures, png, settle, solid};
use crate::host::flush;
use crate::{Element, Fit, Headless, ImageSource, Rgba, Spring, animation, column, image, signal};

const BOX: Rgba = Rgba::rgb(0, 0, 255);

fn open(element: Element, scale: f32) -> Scene {
    let mut scene = Scene::new();
    let root = column().fill().child(element);
    crate::mount(&mut scene, root, 200.0, 200.0, scale);
    settle(&mut scene, 200.0, 200.0, scale);
    scene
}

fn placed(element: Element, scale: f32) -> (Rect, [u16; 4]) {
    let (rect, style) = pictures(&open(element, scale))[0];
    (rect, style.source)
}

#[test]
fn a_smaller_image_is_in_the_middle_of_its_box() {
    let photo = || image(solid(20, 10)).size(40.0, 40.0).fit(Fit::Center);
    let whole = [0, 0, 20, 10];
    let expected = (Rect::new(10.0, 15.0, 20.0, 10.0), whole);
    assert_eq!(placed(photo(), 1.0), expected);
    assert_eq!(placed(photo(), 3.0), expected, "a point for each pixel");
    let dense = photo().pixels_per_point(2.0);
    assert_eq!(
        placed(dense, 2.0),
        (Rect::new(15.0, 17.5, 10.0, 5.0), whole)
    );
}

#[test]
fn an_image_is_cut_on_the_sides_where_it_is_larger_than_its_box() {
    let wide = image(solid(100, 10)).size(40.0, 40.0).fit(Fit::Center);
    let expected = (Rect::new(0.0, 15.0, 40.0, 10.0), [30, 0, 40, 10]);
    assert_eq!(placed(wide, 1.0), expected);
    let dense = image(solid(300, 300))
        .fit(Fit::Center)
        .pixels_per_point(3.0);
    let expected = (Rect::new(0.0, 0.0, 40.0, 40.0), [90, 90, 120, 120]);
    assert_eq!(placed(dense.size(40.0, 40.0), 2.0), expected);
}

#[test]
fn only_the_middle_of_a_file_is_kept() {
    let photo = image(png(400, 8)).size(40.0, 40.0).fit(Fit::Center);
    let scene = open(photo, 2.0);
    let (rect, style) = pictures(&scene)[0];
    assert_eq!(rect, Rect::new(0.0, 16.0, 40.0, 8.0));
    assert_eq!(style.source, [12, 0, 40, 8]);
    let (_, kept) = scene.images.slot(style.image()).expect("the image");
    assert_eq!((kept.width(), kept.height()), (64, 8));
}

#[test]
fn a_box_that_grows_shows_what_was_kept_until_there_is_more() {
    let side = signal(40.0_f32);
    let sides = move || side.get();
    let photo = image(png(400, 400)).fit(Fit::Center);
    let mut scene = open(photo.width(sides).height(sides), 1.0);
    side.set(150.0);
    let mut draw = || {
        flush::flush(&mut scene, 200.0, 200.0, 1.0);
        pictures(&scene)[0].0
    };
    assert_eq!(draw(), Rect::new(43.0, 43.0, 64.0, 64.0));
    let deadline = Instant::now() + Duration::from_secs(30);
    let whole = Rect::new(0.0, 0.0, 150.0, 150.0);
    while draw() != whole && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert_eq!(draw(), whole);
}

#[test]
fn a_drawing_has_a_pixel_for_each_of_the_screen() {
    const DRAWING: &[u8] = b"<svg viewBox='0 0 20 10'><path d='M0 0h20v10H0z'/></svg>";
    let drawing = image(DRAWING).size(40.0, 40.0).fit(Fit::Center);
    let expected = (Rect::new(10.0, 15.0, 20.0, 10.0), [0, 0, 60, 30]);
    assert_eq!(placed(drawing, 3.0), expected);
}

#[test]
fn the_corners_of_a_box_cut_only_what_reaches_them() {
    let radius = |side: u32| {
        let photo = image(solid(side, side)).size(40.0, 40.0).fit(Fit::Center);
        let scene = open(photo.radius(20.0), 1.0);
        let radius = pictures(&scene)[0].1.radii().alike();
        radius.expect("four corners alike")
    };
    assert_eq!([radius(40), radius(80), radius(28)], [20.0, 20.0, 0.0]);
    assert!((12.0..14.0).contains(&radius(36)), "{}", radius(36));
}

#[test]
fn what_is_in_an_image_is_clipped_along_what_shows_of_it() {
    let photo = image(solid(20, 60)).fit(Fit::Center);
    let shown = Rect::new(10.0, 0.0, 20.0, 40.0);
    assert_eq!(clip_around(photo), Some(shown));
    let boxed = image(solid(20, 60)).fit(Fit::Center).background(BOX);
    assert_eq!(clip_around(boxed), Some(Rect::new(0.0, 0.0, 40.0, 40.0)));
}

#[test]
fn it_stays_in_the_middle_of_a_box_that_springs() {
    let is_large = signal(false);
    let side = move || if is_large.get() { 160.0 } else { 40.0 };
    let photo = image(solid(20, 10)).fit(Fit::Center).background(BOX);
    let photo = photo.width(side).height(side);
    let mut scene = open(photo.animate_layout(Spring::default()), 1.0);
    let shown = |scene: &Scene| {
        let layers = scene.order().iter().map(|layer| &scene[*layer]);
        let rects = |of_picture: bool| {
            layers.clone().find_map(|layer| {
                let store = if of_picture {
                    layer.pictures.rects()
                } else {
                    layer.quads.rects()
                };
                let rect = store.iter().find(|rect| rect.w > 0.0)?;
                let ([x, y], [wider, taller]) = (layer.offset(), layer.stretch());
                Some([rect.x + x, rect.y + y, rect.w + wider, rect.h + taller])
            })
        };
        [rects(false), rects(true)].map(|rect| rect.expect("a box and its image"))
    };
    is_large.set(true);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    let mut sides = Vec::new();
    while animation::needs_frames() {
        animation::advance(0.05);
        flush::flush(&mut scene, 200.0, 200.0, 1.0);
        let [frame, photo] = shown(&scene);
        let middle = (frame[2] - 20.0) / 2.0;
        assert!((photo[0] - middle).abs() <= 1.0, "{photo:?} in {frame:?}");
        assert_eq!(photo[2..], [20.0, 10.0]);
        sides.push(frame[2]);
    }
    assert!(sides.iter().any(|side| (50.0..150.0).contains(side)));
}

pub(super) fn halves(width: u32, height: u32) -> Image {
    let texel = |at: u32| [0, 0, 0, if at % width < width / 2 { 0 } else { 255 }];
    let texels: Vec<u8> = (0..width * height).flat_map(texel).collect();
    Image::new(width, height, texels).expect("a valid size")
}

#[test]
fn an_image_in_one_color_is_where_it_would_be_in_its_own() {
    let red = Rgba::rgb(255, 0, 0);
    for (size, scale) in [([20, 10], 1.0), ([20, 10], 3.0), ([90, 10], 1.0)] {
        let photo = move || {
            let source = halves(size[0], size[1]);
            let photo = image(source).size(40.0, 40.0).fit(Fit::Center);
            column().fill().child(photo.tint(red))
        };
        let shown = Headless::new(40.0, 40.0, scale, photo).picture();
        let pixels = shown.pixels();
        let at = |x: f32, y: f32| {
            let [x, y] = [x, y].map(|side| (side * scale) as usize);
            pixels[(y * shown.width() as usize + x) * 4 + 1]
        };
        let right = 20.0 + (size[0] as f32 / 2.0).min(20.0);
        assert_eq!(
            [at(right - 1.0, 20.0), at(21.0, 15.5), at(21.0, 24.5)],
            [0; 3]
        );
        assert_eq!([at(18.5, 20.0), at(21.0, 14.0), at(21.0, 25.5)], [255; 3]);
        assert!(right == 40.0 || at(right + 0.5, 20.0) == 255);
    }
}

#[cfg(target_vendor = "apple")]
#[test]
fn an_icon_of_the_system_is_as_large_as_beside_a_text() {
    let icon = ImageSource::system("rectangle.fill");
    let [width, height] = icon.size_beside_text(17.0).expect("an icon");
    let mut scene = Scene::new();
    let element = image(icon).size(60.0, 60.0).fit(Fit::Center);
    crate::mount(&mut scene, column().child(element), 200.0, 200.0, 2.0);
    let glyphs = scene
        .order()
        .iter()
        .flat_map(|layer| scene[*layer].glyphs.rects());
    let rect = glyphs.copied().find(|rect| rect.w > 0.0).expect("an icon");
    assert!((rect.w - width).abs() <= 0.5 && (rect.h - height).abs() <= 0.5);
    assert!((rect.x + rect.w / 2.0 - 30.0).abs() <= 0.5, "{rect:?}");
}
