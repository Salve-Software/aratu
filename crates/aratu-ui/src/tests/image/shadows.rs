//! Shadows with the shape of an image.

use aratu_scene::{Image, QuadKind, Rect, Scene};

use super::own_size::halves;
use super::{pictures, png, settle, solid};
use crate::host::flush;
use crate::{Element, Fit, Headless, Node, Rgba, Shadow, column, element_ref, image, signal};

const DARK: Shadow = Shadow {
    color: Rgba::new(0, 0, 0, 200),
    blur: 8.0,
    offset: [2.0, 3.0],
    spread: 0.0,
};

fn open(element: Element) -> Scene {
    let mut scene = Scene::new();
    let root = column().fill().child(element);
    crate::mount(&mut scene, root, 200.0, 200.0, 1.0);
    settle(&mut scene, 200.0, 200.0, 1.0);
    scene
}

fn shades(scene: &Scene) -> Vec<(Rect, u32)> {
    let quads = scene.order().iter().map(|layer| &scene[*layer].quads);
    let quads = quads.flat_map(|store| store.rects().iter().zip(store.styles()));
    let shades = quads.filter_map(|(rect, style)| match style.kind() {
        QuadKind::Image { slot } => Some((*rect, slot.into())),
        _ => None,
    });
    shades.collect()
}

fn placed(scene: &Scene) -> Vec<Rect> {
    let shades = shades(scene).into_iter().map(|(rect, _)| rect);
    shades
        .chain(pictures(scene).iter().map(|(rect, _)| *rect))
        .collect()
}

// In the middle of a white screen of 60 points.
fn looks(element: Element) -> Image {
    let framed = column().fill().center().child(element);
    let root = column().fill().background(Rgba::WHITE).child(framed);
    let mut app = Headless::new(60.0, 60.0, 2.0, move || root);
    app.settle();
    app.picture()
}

fn level(image: &Image, [x, y]: [u32; 2]) -> u8 {
    image.pixels()[((y * image.width() + x) * 4) as usize]
}

#[test]
fn it_is_a_box_under_the_picture_of_the_image() {
    let photo = image(solid(20, 10)).size(20.0, 10.0);
    let near = Shadow { blur: 0.0, ..DARK };
    let scene = open(photo.drop_shadow(near).drop_shadow(DARK));
    let far = Rect::new(-10.0, -9.0, 44.0, 34.0);
    let expected = [
        far,
        Rect::new(2.0, 3.0, 20.0, 10.0),
        Rect::new(0.0, 0.0, 20.0, 10.0),
    ];
    assert_eq!(placed(&scene), expected, "the first one over the other");
}

#[test]
fn that_of_an_image_that_fills_its_box_is_the_shadow_of_the_box() {
    let photo = || image(solid(20, 20)).size(28.0, 20.0).radius(6.0);
    let (by_shape, by_box) = (
        looks(photo().drop_shadow(DARK)),
        looks(photo().shadow(DARK)),
    );
    let points = (0..120).flat_map(|y| (0..120).map(move |x| [x, y]));
    for point in points {
        let [one, other] = [&by_shape, &by_box].map(|image| level(image, point));
        assert!(one.abs_diff(other) <= 9, "{one} and {other} at {point:?}");
    }
}

#[test]
fn only_what_shows_of_an_image_casts_it() {
    let flat = Shadow {
        blur: 0.0,
        offset: [0.0, 20.0],
        ..DARK
    };
    for source in [halves(20, 10), halves(200, 100)] {
        let photo = || image(source.clone()).size(20.0, 20.0).fit(Fit::Contain);
        for element in [photo(), photo().tint(Rgba::rgb(9, 9, 9))] {
            let shown = looks(element.drop_shadow(flat));
            let shaded = 255 - 200;
            let [left, right] = [[52, 100], [68, 100]].map(|at| level(&shown, at));
            assert_eq!(left, 255);
            assert!(right.abs_diff(shaded) <= 1, "{right}");
            assert_eq!([[68, 88], [68, 112]].map(|at| level(&shown, at)), [255; 2]);
        }
    }
}

#[test]
fn it_comes_along_with_an_image_that_is_decoded() {
    let mut scene = Scene::new();
    let photo = image(png(40, 40)).size(20.0, 20.0).drop_shadow(DARK);
    crate::mount(&mut scene, column().child(photo), 200.0, 200.0, 1.0);
    assert!(placed(&scene).is_empty());
    settle(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(placed(&scene).len(), 2);
}

#[test]
fn a_change_of_its_color_or_place_makes_nothing_else_again() {
    let is_far = signal(false);
    let shadow = move || Shadow {
        color: if is_far.get() {
            Rgba::BLACK
        } else {
            DARK.color
        },
        offset: [0.0, if is_far.get() { 9.0 } else { 3.0 }],
        ..DARK
    };
    let photo = image(solid(20, 20)).size(20.0, 20.0).drop_shadow(shadow);
    let mut scene = open(photo);
    let before = (shades(&scene), pictures(&scene));
    is_far.set(true);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    let after = (shades(&scene), pictures(&scene));
    assert_eq!((after.0[0].0.y - before.0[0].0.y, after.1), (6.0, before.1));
    assert_eq!(scene.images.len(), 2);
    let (_, shade) = scene.images.slot(after.0[0].1).expect("the shadow");
    let middle = (shade.width() * shade.height() / 2 + shade.width() / 2) as usize;
    assert!(shade.pixels()[middle * 4 + 3] > 240, "as dark as it is now");
}

#[test]
fn it_goes_away_with_the_image() {
    let is_hidden = signal(false);
    let photo = image(solid(20, 20)).size(20.0, 20.0).drop_shadow(DARK);
    let mut scene = open(photo.hidden(move || is_hidden.get()));
    assert_eq!((placed(&scene).len(), scene.images.len()), (2, 2));
    is_hidden.set(true);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!((placed(&scene).len(), scene.images.len()), (0, 1));
    is_hidden.set(false);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(placed(&scene).len(), 2);
}

#[test]
fn an_image_that_is_described_again_has_the_shadows_it_was_told() {
    let photo = || image(solid(20, 20)).size(20.0, 20.0);
    let (all, small) = (element_ref(), image(solid(2, 2)).size(9.0, 9.0));
    let mut scene = open(column().child(small).reference(all));
    let node = Node::new(photo());
    all.node().expect("it is mounted").append(node);
    let mut count_after = |element: Element| {
        node.describe(element);
        flush::flush(&mut scene, 200.0, 200.0, 1.0);
        let mut rects = placed(&scene);
        rects.retain(|rect| rect.w != 9.0);
        let image = Rect::new(0.0, 9.0, 20.0, 20.0);
        assert_eq!(rects.pop(), Some(image), "over its shadows");
        rects.len()
    };
    assert_eq!(count_after(photo().drop_shadow(DARK)), 1);
    assert_eq!(count_after(photo().drop_shadow(DARK).drop_shadow(DARK)), 2);
    assert_eq!(count_after(photo()), 0);
}
