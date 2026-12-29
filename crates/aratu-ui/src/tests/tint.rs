//! Images in one color, which are drawn as glyphs.

use std::sync::Arc;
use std::time::{Duration, Instant};

use aratu_image::encode_png;
use aratu_scene::{AtlasChange, GlyphStyle, Image, Rect, Scene};

use super::{BLUE, GREEN, RED};
use crate::host::flush;
use crate::{
    Corners, Element, Fit, Headless, ImageSource, Node, Rgba, Spring, Template, Weight, animation,
    column, image, mount, row, signal, text_input,
};

const DISC: &[u8] = b"<svg viewBox='0 0 4 4'><circle cx='2' cy='2' r='2' fill='#f00'/></svg>";

fn halves(width: u32, height: u32) -> Image {
    let texel = |at: u32| [0, 0, 0, if at % width < width / 2 { 0 } else { 255 }];
    let texels: Vec<u8> = (0..width * height).flat_map(texel).collect();
    Image::new(width, height, texels).expect("a valid size")
}

fn glyphs(scene: &Scene) -> Vec<(Rect, GlyphStyle)> {
    let layers = scene.order().iter().map(|layer| &scene[*layer].glyphs);
    let glyphs = layers.flat_map(|store| store.rects().iter().zip(store.styles()));
    let shown = glyphs.filter(|(rect, _)| rect.w > 0.0);
    shown.map(|(rect, style)| (*rect, *style)).collect()
}

fn picture_count(scene: &Scene) -> usize {
    let layers = scene.order().iter().map(|layer| &scene[*layer].pictures);
    let shown = |rects: &[Rect]| rects.iter().filter(|rect| rect.w > 0.0).count();
    layers.map(|store| shown(store.rects())).sum()
}

fn coverage(scene: &Scene, style: &GlyphStyle) -> Vec<u8> {
    let rows = scene.atlas.texels().rows(style.atlas.into());
    rows.flatten().copied().collect()
}

fn show(scene: &mut Scene, element: Element) {
    let all = column().fill().child(element);
    mount(scene, all, 200.0, 100.0, 2.0);
}

fn open(element: Element) -> Scene {
    let mut scene = Scene::new();
    show(&mut scene, element);
    scene
}

fn draw(scene: &mut Scene) {
    flush::flush(scene, 200.0, 100.0, 2.0);
}

#[test]
fn it_is_there_from_the_first_frame_in_the_color_it_got() {
    for source in [ImageSource::from(DISC), halves(24, 24).into()] {
        let scene = open(image(move || source.clone()).size(12.0, 12.0).tint(GREEN));
        let [(rect, style)] = glyphs(&scene)[..] else {
            panic!("one glyph")
        };
        assert_eq!(
            (rect, style.color),
            (Rect::new(0.0, 0.0, 12.0, 12.0), GREEN)
        );
        assert_eq!(style.atlas[2..], [24, 24], "a texel for each pixel");
        assert_eq!(picture_count(&scene), 0);
        let middle = coverage(&scene, &style)[24 * 12 + 13];
        assert_eq!(middle, 255);
    }
}

#[test]
fn another_color_sends_no_pixels() {
    let color = signal(RED);
    let icon = image(DISC).size(16.0, 16.0).tint(move || color.get());
    let mut scene = open(icon);
    scene.atlas.take_dirty();
    let before = glyphs(&scene)[0].1;
    color.set(BLUE);
    draw(&mut scene);
    let after = glyphs(&scene)[0].1;
    assert_eq!((before.color, after.color), (RED, BLUE));
    assert_eq!(after.atlas, before.atlas);
    assert!(!scene.atlas.is_dirty());
}

#[test]
fn two_of_a_size_share_their_pixels_whatever_their_colors() {
    let icon = |color| image(DISC).size(16.0, 16.0).tint(color);
    let scene = open(row().child(icon(RED)).child(icon(BLUE)));
    let [(_, one), (_, other)] = glyphs(&scene)[..] else {
        panic!("two glyphs")
    };
    assert_eq!(one.atlas, other.atlas);
    assert_eq!([one.color, other.color], [RED, BLUE]);
}

#[test]
fn a_node_gets_a_tint_changes_it_and_goes_without() {
    let picture = || image(halves(8, 8)).size(8.0, 8.0);
    let node = Node::new(picture());
    let mut scene = open(column().node(node));
    let mut shown = |change: &dyn Fn()| {
        change();
        draw(&mut scene);
        let colors: Vec<Rgba> = glyphs(&scene)
            .iter()
            .map(|(_, glyph)| glyph.color)
            .collect();
        (colors, picture_count(&scene))
    };
    assert_eq!(shown(&|| ()), (vec![], 1));
    assert_eq!(shown(&|| node.set_tint(RED)), (vec![RED], 0));
    assert_eq!(shown(&|| node.set_tint(BLUE)), (vec![BLUE], 0));
    assert_eq!(shown(&|| node.set_tint(None)), (vec![], 1));
    assert_eq!(
        shown(&|| node.describe(picture().tint(GREEN))),
        (vec![GREEN], 0)
    );
    let describe_and_tint = || {
        node.describe(picture());
        node.set_tint(RED);
    };
    assert_eq!(shown(&describe_and_tint), (vec![RED], 0));
    assert_eq!(shown(&|| node.describe(picture())), (vec![], 1));
}

#[test]
fn a_node_that_waits_and_a_copy_of_a_template_keep_their_tint() {
    let waiting = Node::new(image(DISC).size(8.0, 8.0));
    waiting.set_tint(BLUE);
    let copy = Template::new(image(DISC).size(8.0, 8.0).tint(GREEN)).copy();
    let scene = open(column().node(waiting).node(copy));
    let colors: Vec<Rgba> = glyphs(&scene)
        .iter()
        .map(|(_, glyph)| glyph.color)
        .collect();
    assert_eq!(colors, [BLUE, GREEN]);
}

#[test]
fn a_photo_is_covered_on_another_thread_and_leaves_what_is_there_until_then() {
    let photo: Arc<[u8]> = encode_png(&halves(640, 480)).into();
    let is_tinted = signal(false);
    let node = Node::new(image(ImageSource::Bytes(photo)).size(64.0, 48.0));
    let mut scene = open(column().node(node));
    let mut wait_for = |is_done: &dyn Fn(&Scene) -> bool| {
        let start = Instant::now();
        while !is_done(&scene) && start.elapsed() < Duration::from_secs(30) {
            std::thread::sleep(Duration::from_millis(1));
            draw(&mut scene);
            let shown = picture_count(&scene) + glyphs(&scene).len();
            assert!(
                shown <= 1 && (!is_tinted.get() || shown == 1),
                "never both, or none"
            );
        }
        assert!(is_done(&scene));
    };
    wait_for(&|scene| picture_count(scene) == 1);
    is_tinted.set(true);
    node.set_tint(RED);
    wait_for(&|scene| glyphs(scene).len() == 1);
    let (rect, style) = glyphs(&scene)[0];
    assert_eq!(rect, Rect::new(0.0, 0.0, 64.0, 48.0));
    assert_eq!(
        coverage(&scene, &style)[..128],
        [[0; 64], [255; 64]].concat()
    );
}

#[test]
fn it_is_fitted_and_rounded_as_an_image_in_its_colors() {
    let wide = || image(halves(40, 20)).size(20.0, 20.0).tint(RED);
    let shown = |element: Element| {
        let scene = open(element);
        let (rect, style) = glyphs(&scene)[0];
        (rect, coverage(&scene, &style))
    };
    let (rect, whole) = shown(wide().fit(Fit::Contain));
    assert_eq!(
        (rect, whole.len()),
        (Rect::new(0.0, 5.0, 20.0, 10.0), 40 * 20)
    );
    let (rect, cut) = shown(wide().fit(Fit::Cover));
    assert_eq!(
        (rect, cut.len()),
        (Rect::new(0.0, 0.0, 20.0, 20.0), 40 * 40)
    );
    assert_eq!([cut[0], cut[39]], [0, 255]);
    let (_, round) = shown(wide().radius(8.0).corners(Corners::RIGHT));
    assert_eq!([round[39], round[40 * 39 + 39]], [0; 2]);
    assert_eq!(round[40 * 20 + 39], 255);
}

#[test]
fn it_is_whole_after_the_atlas_was_packed() {
    let (mut scene, color) = (Scene::new(), signal(RED));
    scene.make_room([300, 40], []).expect("room in a new atlas");
    scene.atlas.allocate(300, 40).expect("what goes away");
    let icon = image(DISC).size(16.0, 16.0).tint(move || color.get());
    show(&mut scene, icon);
    let (_, first) = glyphs(&scene)[0];
    let before = coverage(&scene, &first);
    let packed = scene.make_room([4_000, 3_000], []);
    assert!(matches!(packed, Some(AtlasChange::Packed(_))));
    assert_ne!(glyphs(&scene)[0].1.atlas, first.atlas, "it moved");
    for next in [GREEN, BLUE] {
        color.set(next);
        draw(&mut scene);
        let (_, style) = glyphs(&scene)[0];
        assert_eq!(style.color, next);
        assert_eq!(coverage(&scene, &style), before);
    }
}

#[test]
fn it_grows_along_with_a_box_that_springs() {
    let side = signal(20.0);
    let icon = image(DISC).tint(RED).animate_layout(Spring::default());
    let mut scene = open(icon.size(20.0, 20.0).width(move || side.get()));
    side.set(60.0);
    draw(&mut scene);
    animation::advance(0.05);
    draw(&mut scene);
    let layers = scene.order().iter().map(|layer| &scene[*layer]);
    let mut stretched = layers.filter(|layer| layer.stretch() != [0.0; 2]);
    let layer = stretched.next().expect("a layer of its own");
    assert_eq!(
        layer
            .glyphs
            .rects()
            .iter()
            .filter(|rect| rect.w > 0.0)
            .count(),
        1
    );
    let now = layer.glyphs.rects()[0].w + layer.stretch()[0];
    assert!((20.0..60.0).contains(&now), "{now}");
    animation::advance(5.0);
    draw(&mut scene);
    assert_eq!(glyphs(&scene)[0].1.atlas[2], 120, "drawn anew at its size");
}

#[test]
fn an_icon_that_the_system_lacks_shows_nothing() {
    let scene = open(image(ImageSource::system("no.such.icon")).size(20.0, 20.0));
    assert_eq!((glyphs(&scene).len(), picture_count(&scene)), (0, 0));
}

#[cfg(target_vendor = "apple")]
#[test]
fn an_icon_of_the_system_fits_in_its_box_in_black_or_in_its_tint() {
    let bar = || image(ImageSource::system("rectangle.fill")).size(40.0, 20.0);
    let scene = open(bar().fit(Fit::Contain));
    let (rect, style) = glyphs(&scene)[0];
    assert_eq!(style.color, Rgba::BLACK);
    assert_eq!(rect.h, 20.0);
    assert!(rect.w > 22.0 && rect.w < 32.0 && rect.x > 3.0, "{rect:?}");
    assert_eq!(
        coverage(&scene, &style)[usize::from(style.atlas[2]) * 20 + 20],
        255
    );
    let scene = open(bar().tint(GREEN));
    let (rect, style) = glyphs(&scene)[0];
    assert_eq!((rect.w, style.color), (40.0, GREEN));
}

#[cfg(target_vendor = "apple")]
#[test]
fn icons_of_the_system_in_boxes_of_their_size_are_in_one_scale() {
    let lines_of = |name: &str| {
        let icon = ImageSource::system(name).weight(Weight::BLACK);
        let [width, height] = icon.size_beside_text(80.0).expect("an icon");
        let scene = open(image(icon).size(width, height));
        let style = glyphs(&scene)[0].1;
        let [columns, rows] = [style.atlas[2], style.atlas[3]].map(usize::from);
        let texels = coverage(&scene, &style);
        let middle = &texels[rows / 2 * columns..][..columns];
        let covered = middle.iter().filter(|texel| **texel > 128).count();
        (width, covered)
    };
    let (square, wide) = (lines_of("square"), lines_of("rectangle"));
    assert!(wide.0 > square.0 + 10.0, "{wide:?} and {square:?}");
    assert!(
        square.1 > 10 && square.1.abs_diff(wide.1) <= 2,
        "{wide:?} and {square:?}"
    );
}

#[test]
fn only_icons_of_the_system_have_a_size_beside_a_text() {
    let image = ImageSource::url("https://aratu.dev/crab.png");
    assert_eq!(image.size_beside_text(20.0), None);
    let icon = ImageSource::system("no.such.icon");
    assert_eq!(icon.size_beside_text(20.0), None);
}

#[cfg(target_vendor = "apple")]
#[test]
fn an_icon_of_the_system_has_lines_as_heavy_as_asked() {
    let ink = |weight| {
        let icon = ImageSource::system("heart").weight(weight);
        let scene = open(image(icon).size(40.0, 40.0));
        let texels = coverage(&scene, &glyphs(&scene)[0].1);
        texels.iter().map(|texel| u32::from(*texel)).sum::<u32>()
    };
    let [light, regular, bold] = [Weight::LIGHT, Weight::REGULAR, Weight::BOLD].map(ink);
    assert!(
        light < regular && regular < bold,
        "{light} {regular} {bold}"
    );
}

#[test]
fn the_caret_of_a_field_follows_its_tint() {
    let (words, focused, color) = (signal(String::new()), signal(true), signal(RED));
    let field = move || {
        let field = text_input(words).width(100.0).focused(focused);
        field.tint(move || color.get())
    };
    let mut app = Headless::new(200.0, 100.0, 1.0, field);
    app.settle();
    let mut carets = |of: Rgba| {
        app.settle();
        let scene = app.scene();
        let layers = scene.order().iter().map(|layer| &scene[*layer].quads);
        let quads = layers.flat_map(|quads| quads.rects().iter().zip(quads.styles()));
        let is_caret = |(rect, style): &(&Rect, _)| rect.w > 0.0 && rect.w <= 3.0 && *style == of;
        quads
            .map(|(rect, style)| (rect, style.fill))
            .filter(is_caret)
            .count()
    };
    assert_eq!([carets(RED), carets(BLUE)], [1, 0]);
    color.set(BLUE);
    assert_eq!([carets(RED), carets(BLUE)], [0, 1]);
}
