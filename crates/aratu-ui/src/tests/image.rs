mod moving;
mod own_size;
mod shadows;
mod states;

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use aratu_image::encode_png;
use aratu_render::{ChangeTracker, SceneChanges, Viewport};
use aratu_scene::{Image, ImageStyle, Layer, Rect, Rgba, Scene};
use aratu_shell::Waker;

use crate::host::pictures::decoded::is_any_decoding;
use crate::host::wishes::wishes;
use crate::host::{environment, flush, rest};
use crate::{Element, Fit, Headless, ImageSource, column, image, row, scroll, show, signal};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

fn solid(width: u32, height: u32) -> Image {
    Image::new(width, height, vec![255; (width * height * 4) as usize]).expect("a valid size")
}

fn png(width: u32, height: u32) -> Arc<[u8]> {
    let texels = vec![200; (width * height * 4) as usize];
    encode_png(&Image::new(width, height, texels).expect("a valid size")).into()
}

fn pictures(scene: &Scene) -> Vec<(Rect, ImageStyle)> {
    let mut shown = Vec::new();
    for layer in scene.order() {
        let store = &scene[*layer].pictures;
        for (rect, style) in store.rects().iter().zip(store.styles()) {
            if rect.w > 0.0 && rect.h > 0.0 {
                shown.push((*rect, *style));
            }
        }
    }
    shown
}

fn settle(scene: &mut Scene, width: f32, height: f32, scale: f32) {
    let deadline = Instant::now() + Duration::from_secs(30);
    while Instant::now() < deadline {
        flush::flush(scene, width, height, scale);
        if !pictures(scene).is_empty() {
            return;
        }
        std::thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn a_drawing_is_made_as_large_as_its_box() {
    const DRAWING: &[u8] = b"<svg viewBox='0 0 2 1'><path d='M0 0h2v1H0z'/></svg>";
    let mut scene = Scene::new();
    let root = column().child(image(DRAWING).size(160.0, 80.0));
    crate::mount(&mut scene, root, 200.0, 100.0, 2.0);
    settle(&mut scene, 200.0, 100.0, 2.0);

    let shown = pictures(&scene);
    assert_eq!(shown[0].0, Rect::new(0.0, 0.0, 160.0, 80.0));
    assert_eq!(shown[0].1.source, [0, 0, 320, 160], "and not two texels");
}

#[test]
fn decoded_pixels_fill_the_box_at_once() {
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .child(image(solid(2, 2)).size(40.0, 20.0).fit(Fit::Fill));

    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);

    let shown = pictures(&scene);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].0, Rect::new(0.0, 0.0, 40.0, 20.0));
    assert_eq!(shown[0].1.source, [0, 0, 2, 2]);
}

#[test]
fn cover_crops_the_middle_of_the_image_to_the_box() {
    let mut scene = Scene::new();
    let root = column().fill().child(image(solid(40, 20)).size(20.0, 20.0));

    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);

    let shown = pictures(&scene);
    assert_eq!(shown[0].0, Rect::new(0.0, 0.0, 20.0, 20.0));
    assert_eq!(
        shown[0].1.source,
        [10, 0, 20, 20],
        "the square in the middle"
    );
}

#[test]
fn contain_shows_all_of_the_image_centered_in_the_box() {
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .child(image(solid(40, 20)).size(20.0, 20.0).fit(Fit::Contain));

    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);

    let shown = pictures(&scene);
    assert_eq!(shown[0].0, Rect::new(0.0, 5.0, 20.0, 10.0));
    assert_eq!(shown[0].1.source, [0, 0, 40, 20]);
}

fn mounted_with_a_mark(picture: Element) -> Scene {
    let mut scene = Scene::new();
    let mark = row().size(100.0, 100.0).background(RED);
    let picture = picture.size(40.0, 40.0).clip();
    let root = scroll().fill().child(picture.child(mark));
    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);
    scene
}

fn clip_of_mark(scene: &Scene) -> Option<Rect> {
    let mut layers = scene.order().iter().map(|layer| &scene[*layer]);
    let holds_mark = |layer: &&Layer| layer.quads.styles().iter().any(|quad| quad.fill == RED);
    let clip = layers.find(holds_mark)?.clip()?;
    Some(clip.rect)
}

fn clip_around(picture: Element) -> Option<Rect> {
    clip_of_mark(&mounted_with_a_mark(picture))
}

#[test]
fn what_is_in_a_whole_picture_is_clipped_along_it_from_the_first_frame() {
    let clip_inside = |picture: Element| clip_around(picture.fit(Fit::Contain));
    let whole = Some(Rect::new(0.0, 10.0, 40.0, 20.0));
    assert_eq!(clip_inside(image(solid(40, 20))), whole);
    let tapped = image(solid(40, 20)).on_tap(|| {});
    assert_eq!(clip_inside(tapped), whole, "its box shows nothing");
    let boxed = image(solid(40, 20)).background(BLUE);
    assert_eq!(clip_inside(boxed), Some(Rect::new(0.0, 0.0, 40.0, 40.0)));
}

#[test]
fn what_is_in_a_picture_that_is_not_there_is_not_clipped_along_the_one_before() {
    let is_there = signal(true);
    let source = move || {
        if is_there.get() {
            ImageSource::Pixels(solid(40, 20))
        } else {
            ImageSource::Static(b"no image")
        }
    };
    let mut scene = mounted_with_a_mark(image(source).fit(Fit::Contain));
    settle(&mut scene, 200.0, 100.0, 1.0);
    let clip = clip_of_mark(&scene).expect("a clip");
    assert_eq!(clip, Rect::new(0.0, 10.0, 40.0, 20.0));
    is_there.set(false);
    settle(&mut scene, 200.0, 100.0, 1.0);
    let clip = clip_of_mark(&scene).expect("a clip");
    assert_eq!(clip, Rect::new(0.0, 0.0, 40.0, 40.0));
}

#[test]
fn what_is_in_a_whole_picture_is_clipped_along_its_box_while_that_shows() {
    let is_seen = signal(false);
    let color = move |seen: Rgba| {
        move || {
            if is_seen.get() {
                seen
            } else {
                Rgba::TRANSPARENT
            }
        }
    };
    let whole = || image(solid(40, 20)).fit(Fit::Contain);
    for picture in [
        whole().background(color(BLUE)),
        whole().border(1.0, color(BLUE)),
    ] {
        is_seen.set(false);
        let mut scene = mounted_with_a_mark(picture);
        let along_the_picture = clip_of_mark(&scene).map(|clip| clip.h);
        for (seen, height) in [(true, 38.0..=40.0), (false, 18.0..=20.0)] {
            is_seen.set(seen);
            flush::flush(&mut scene, 200.0, 100.0, 1.0);
            let clip = clip_of_mark(&scene).expect("a clip");
            assert!(
                height.contains(&clip.h),
                "{clip:?} after {along_the_picture:?}"
            );
        }
    }
}

#[test]
fn the_element_radius_rounds_the_picture() {
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .child(image(solid(4, 4)).size(40.0, 40.0).radius(20.0));

    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);

    assert_eq!(pictures(&scene)[0].1.radii().alike(), Some(20.0));
}

#[test]
fn an_encoded_image_is_decoded_at_the_size_of_its_box() {
    let mut scene = Scene::new();
    let bytes = png(256, 128);
    let root = column().fill().child(image(bytes).size(32.0, 16.0));

    crate::mount(&mut scene, root, 200.0, 100.0, 2.0);
    settle(&mut scene, 200.0, 100.0, 2.0);

    let shown = pictures(&scene);
    assert_eq!(shown.len(), 1);
    assert_eq!(shown[0].0, Rect::new(0.0, 0.0, 32.0, 16.0));
    let image = scene
        .images
        .slot(shown[0].1.image())
        .expect("the decoded image")
        .1;
    assert_eq!(
        (image.width(), image.height()),
        (64, 32),
        "two pixels per point"
    );
}

#[test]
fn an_image_shown_whole_is_made_no_larger_than_it_shows() {
    let mut scene = Scene::new();
    let bytes = png(256, 128);
    let root = column()
        .fill()
        .child(image(bytes).size(32.0, 32.0).fit(Fit::Contain));

    crate::mount(&mut scene, root, 200.0, 100.0, 2.0);
    settle(&mut scene, 200.0, 100.0, 2.0);

    let shown = pictures(&scene);
    assert_eq!(shown[0].0, Rect::new(0.0, 8.0, 32.0, 16.0));
    let image = scene.images.slot(shown[0].1.image()).expect("the image").1;
    assert_eq!((image.width(), image.height()), (64, 32), "not 128 by 64");
}

#[test]
fn an_image_whose_box_grows_shows_at_its_last_size_until_the_next_is_made() {
    let mut scene = Scene::new();
    let side = signal(16.0_f32);
    let bytes = png(512, 512);
    let picture = image(bytes)
        .width(move || side.get())
        .height(move || side.get());
    crate::mount(
        &mut scene,
        column().fill().child(picture),
        200.0,
        200.0,
        1.0,
    );
    settle(&mut scene, 200.0, 200.0, 1.0);
    let made = |scene: &Scene| {
        let shown = pictures(scene);
        let image = scene.images.slot(shown[0].1.image()).expect("the image").1;
        (shown[0].0.w, image.width())
    };
    assert_eq!(made(&scene), (16.0, 16));

    side.set(128.0);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(made(&scene), (128.0, 16), "the small one, stretched");
    let deadline = Instant::now() + Duration::from_secs(30);
    while made(&scene).1 != 128 && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
        flush::flush(&mut scene, 200.0, 200.0, 1.0);
    }
    assert_eq!(made(&scene), (128.0, 128));
    assert_eq!(scene.images.len(), 2, "the small one among the spares");
}

#[test]
fn an_image_in_an_element_at_rest_grown_is_made_for_the_size_it_shows() {
    let mut scene = Scene::new();
    let grown = signal(1.0_f32);
    let bytes = png(1024, 1024);
    let picture = image(bytes).size(32.0, 64.0).fit(Fit::Contain);
    let picture = picture.scale(move || grown.get());
    crate::mount(
        &mut scene,
        column().fill().child(picture),
        200.0,
        200.0,
        1.0,
    );
    settle(&mut scene, 200.0, 200.0, 1.0);
    let made = |scene: &mut Scene, expected: u32| {
        let deadline = Instant::now() + Duration::from_secs(30);
        loop {
            std::thread::sleep(Duration::from_millis(5));
            flush::flush(scene, 200.0, 200.0, 1.0);
            let image = pictures(scene)[0].1.image();
            let width = scene.images.slot(image).expect("the image").1.width();
            let is_done = width == expected && wishes().sharpen_at.is_none();
            if is_done || Instant::now() > deadline {
                return width;
            }
        }
    };
    assert_eq!(made(&mut scene, 32), 32);

    grown.set(2.5);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert!(
        wishes().sharpen_at.is_some(),
        "it waits to see that it stays"
    );
    assert_eq!(
        made(&mut scene, 96),
        96,
        "√2 cubed times as fine, to a multiple of 16"
    );

    grown.set(200.0);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(made(&mut scene, 1024), 1024, "no larger than the image");

    grown.set(1.0);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(made(&mut scene, 32), 32);
}

#[test]
#[cfg_attr(
    not(target_vendor = "apple"),
    ignore = "it is about what an iPhone does itself"
)]
fn a_photo_from_a_file_is_read_by_the_system_where_there_is_one() {
    let file = concat!(
        env!("CARGO_MANIFEST_DIR"),
        "/../aratu-image/tests/fixtures/turned.jpg"
    );
    let mut scene = Scene::new();
    let root = column()
        .fill()
        .child(image(std::path::PathBuf::from(file)).size(16.0, 32.0));
    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);
    settle(&mut scene, 200.0, 100.0, 1.0);

    let shown = pictures(&scene);
    assert_eq!(shown.len(), 1, "shown");
    let image = scene.images.slot(shown[0].1.image()).expect("the image").1;
    assert_eq!((image.width(), image.height()), (16, 32), "upright");
}

#[test]
fn an_image_that_is_decoded_wakes_the_app_that_was_started() {
    let woken = Arc::new(AtomicBool::new(false));
    let flag = Arc::clone(&woken);
    rest::set_waker(Waker::new(move || flag.store(true, Ordering::SeqCst)));
    let mut scene = Scene::new();
    let root = column().fill().child(image(png(64, 64)).size(16.0, 16.0));
    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);

    let deadline = Instant::now() + Duration::from_secs(30);
    while !woken.load(Ordering::SeqCst) && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
    }
    assert!(woken.load(Ordering::SeqCst), "nothing else would draw it");
}

#[test]
fn a_wide_image_in_a_tall_box_grows_finer_as_far_as_its_own_width_allows() {
    let mut scene = Scene::new();
    let grown = signal(1.0_f32);
    let picture = image(png(2048, 512)).size(64.0, 1_000.0).fit(Fit::Contain);
    let picture = picture.scale(move || grown.get());
    crate::mount(
        &mut scene,
        column().fill().child(picture),
        200.0,
        1_000.0,
        2.0,
    );
    grown.set(8.0);
    flush::flush(&mut scene, 200.0, 1_000.0, 2.0);
    std::thread::sleep(Duration::from_millis(150));
    let deadline = Instant::now() + Duration::from_secs(30);
    let mut width = 0;
    while width != 1_024 && Instant::now() < deadline {
        flush::flush(&mut scene, 200.0, 1_000.0, 2.0);
        let shown = pictures(&scene);
        width = shown
            .first()
            .and_then(|(_, style)| scene.images.slot(style.image()))
            .map_or(0, |(_, image)| image.width());
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(width, 1_024, "64 points, twice, eight times");
}

#[test]
fn an_image_with_all_its_pixels_serves_every_larger_size() {
    let mut scene = Scene::new();
    let (bytes, side) = (png(24, 24), signal(20.0_f32));
    let grows = image(Arc::clone(&bytes));
    let grows = grows.width(move || side.get()).height(move || side.get());
    let later = move || image(Arc::clone(&bytes)).size(90.0, 90.0);
    let later = show(move || side.get() > 60.0, later);
    let root = column().fill().child(grows).child(later);
    crate::mount(&mut scene, root, 200.0, 200.0, 1.0);
    settle(&mut scene, 200.0, 200.0, 1.0);
    for larger in [40.0, 100.0] {
        side.set(larger);
        flush::flush(&mut scene, 200.0, 200.0, 1.0);
        assert!(!is_any_decoding(), "{larger} points");
    }
    assert_eq!((pictures(&scene).len(), scene.images.len()), (2, 1));
    side.set(10.0);
    let width_of_its_pixels = |scene: &Scene| {
        let shown = pictures(scene);
        let image = scene.images.slot(shown[0].1.image());
        image.map_or(0, |(_, image)| image.width())
    };
    let deadline = Instant::now() + Duration::from_secs(30);
    while width_of_its_pixels(&scene) == 24 && Instant::now() < deadline {
        flush::flush(&mut scene, 200.0, 200.0, 1.0);
        std::thread::sleep(Duration::from_millis(1));
    }
    let width = width_of_its_pixels(&scene);
    assert!((10..24).contains(&width), "{width}: it takes less memory");
}

#[test]
fn elements_showing_the_same_bytes_at_one_size_share_a_decode() {
    let mut scene = Scene::new();
    let bytes = png(8, 8);
    let avatar = |bytes: &Arc<[u8]>| image(Arc::clone(bytes)).size(16.0, 16.0);
    let root = column()
        .fill()
        .child(avatar(&bytes))
        .child(avatar(&bytes))
        .child(avatar(&bytes));

    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);
    settle(&mut scene, 200.0, 100.0, 1.0);
    std::thread::sleep(Duration::from_millis(20));
    flush::flush(&mut scene, 200.0, 100.0, 1.0);

    assert_eq!(pictures(&scene).len(), 3);
    assert_eq!(scene.images.len(), 1);
}

#[test]
fn a_reactive_source_switches_the_picture_to_the_other_image() {
    let mut scene = Scene::new();
    let first = solid(2, 2);
    let second = solid(3, 3);
    let flipped = signal(false);
    let source = {
        let (first, second) = (first.clone(), second.clone());
        move || {
            ImageSource::Pixels(if flipped.get() {
                second.clone()
            } else {
                first.clone()
            })
        }
    };
    let root = column()
        .fill()
        .child(image(source).size(10.0, 10.0).fit(Fit::Fill));
    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);
    let before = pictures(&scene)[0].1;

    flipped.set(true);
    flush::flush(&mut scene, 200.0, 100.0, 1.0);

    let after = pictures(&scene)[0].1;
    assert_eq!(before.source, [0, 0, 2, 2]);
    assert_eq!(after.source, [0, 0, 3, 3]);
    assert_ne!(after.image(), before.image());
}

#[test]
fn an_image_nobody_shows_waits_among_the_spares_until_they_pass_the_budget() {
    let mut scene = Scene::new();
    let big: Vec<Image> = (0..6).map(|_| solid(1024, 1024)).collect();
    let shown = signal(6_usize);
    let root = column()
        .fill()
        .children(big.iter().enumerate().map(|(at, picture)| {
            let picture = picture.clone();
            image(move || ImageSource::Pixels(picture.clone()))
                .size(10.0, 10.0)
                .hidden(move || at >= shown.get())
        }));
    crate::mount(&mut scene, root, 200.0, 200.0, 1.0);
    assert_eq!(scene.images.len(), 6, "all of them shown");

    shown.set(1);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);

    assert_eq!(pictures(&scene).len(), 1);
    assert_eq!(
        scene.images.len(),
        5,
        "the shown one and four spares of 4 MB"
    );
    assert_eq!(scene.images.bytes(), 5 << 22);

    shown.set(2);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(
        scene.images.len(),
        6,
        "the evicted image comes back, the spares stay"
    );
}

#[test]
fn images_no_element_shows_are_let_go_when_the_app_is_out_of_sight() {
    let mut scene = Scene::new();
    let shown = signal(3_usize);
    let root = column().fill().children((0..3).map(|at| {
        let picture = solid(64, 64 + at as u32);
        image(move || ImageSource::Pixels(picture.clone()))
            .size(10.0, 10.0)
            .hidden(move || at >= shown.get())
    }));
    crate::mount(&mut scene, root, 200.0, 200.0, 1.0);
    shown.set(1);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(scene.images.len(), 3, "two spares");

    environment::set_app_state(&mut scene, crate::AppState::Inactive);
    assert_eq!(scene.images.len(), 3, "still in sight");
    environment::set_app_state(&mut scene, crate::AppState::Hidden);
    assert_eq!(scene.images.len(), 1, "only the one shown");
    assert_eq!(pictures(&scene).len(), 1);

    shown.set(3);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(pictures(&scene).len(), 3, "made again when shown");
}

#[test]
fn pixels_go_with_their_element_once_the_app_has_them_no_more() {
    let mut scene = Scene::new();
    let (kept, is_there) = (solid(4, 4), signal(true));
    let (first, second) = (kept.clone(), solid(6, 6));
    let given = RefCell::new(vec![second, first]);
    let shown = move || {
        let mut given = given.borrow_mut();
        let [one, other] = [given.pop(), given.pop()].map(|image| image.expect("an image"));
        let one = image(one).size(20.0, 20.0);
        row().child(one).child(image(other).size(20.0, 20.0))
    };
    let root = column().child(show(move || is_there.get(), shown));
    crate::mount(&mut scene, root, 200.0, 100.0, 1.0);
    settle(&mut scene, 200.0, 100.0, 1.0);
    assert_eq!(scene.images.len(), 2);
    let view = Viewport {
        width: 200,
        height: 100,
        scale: 1.0,
    };
    let mut of_a_renderer = SceneChanges::default();
    ChangeTracker::default().collect(&mut scene, view, Instant::now(), &mut of_a_renderer);
    assert_eq!(of_a_renderer.images().len(), 2);
    is_there.set(false);
    flush::flush(&mut scene, 200.0, 100.0, 1.0);
    assert_eq!(
        scene.images.bytes(),
        kept.byte_len(),
        "it may show that again"
    );
}

#[test]
fn an_image_no_element_waits_for_any_more_is_not_shown_or_kept() {
    let mut scene = Scene::new();
    let shown = signal(true);
    let bytes = png(512, 512);
    let root = column()
        .fill()
        .child(image(bytes).size(64.0, 64.0).hidden(move || !shown.get()));
    crate::mount(&mut scene, root, 200.0, 200.0, 1.0);

    shown.set(false);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    std::thread::sleep(Duration::from_millis(100));
    flush::flush(&mut scene, 200.0, 200.0, 1.0);

    assert!(pictures(&scene).is_empty());
    assert_eq!(
        scene.images.len(),
        0,
        "cancelled, or dropped when it came back"
    );
}

#[test]
fn an_app_that_has_settled_shows_its_images() {
    let photo = ImageSource::Bytes(png(640, 480));
    let page = move || column().fill().child(image(photo).size(64.0, 48.0));
    let mut app = Headless::new(200.0, 200.0, 1.0, page);
    app.settle();
    let shown = app
        .scene()
        .layers()
        .iter()
        .map(|layer| layer.pictures.len());
    assert_eq!(shown.sum::<usize>(), 1);
}

#[test]
fn an_image_shows_beside_what_changes_in_each_pass() {
    let photo = ImageSource::Bytes(png(800, 600));
    let page = move || {
        let size = signal([0.0; 2]);
        let height = move || size.get()[1] + 1.0;
        let grows = row().height(height).shrink(0.0).measure(size);
        let photo = image(photo).size(64.0, 48.0).shrink(0.0);
        column().fill().child(photo).child(grows)
    };
    let mut app = Headless::new(200.0, 200.0, 1.0, page);
    app.settle();
    assert_eq!(pictures(app.scene()).len(), 1);
}

#[test]
fn an_image_shows_in_a_size_it_has_until_its_own_is_decoded() {
    let is_open = signal(false);
    let small = png(640, 480);
    let large = Arc::clone(&small);
    let photo = move || image(Arc::clone(&large)).size(160.0, 120.0);
    let root = column()
        .fill()
        .child(image(small).size(32.0, 24.0))
        .child(show(move || is_open.get(), photo));
    let mut scene = Scene::new();
    crate::mount(&mut scene, root, 200.0, 200.0, 1.0);
    settle(&mut scene, 200.0, 200.0, 1.0);

    is_open.set(true);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    let images = |scene: &Scene| -> Vec<u32> {
        let shown = pictures(scene).into_iter();
        shown.map(|(_, style)| style.image()).collect()
    };
    let [first, second] = images(&scene)[..] else {
        panic!("both show at once: {:?}", images(&scene));
    };
    assert_eq!(first, second);
    let deadline = Instant::now() + Duration::from_secs(30);
    while images(&scene)[1] == first && Instant::now() < deadline {
        std::thread::sleep(Duration::from_millis(1));
        flush::flush(&mut scene, 200.0, 200.0, 1.0);
    }
    let (_, own) = scene.images.slot(images(&scene)[1]).expect("its image");
    assert!(own.width() >= 160, "{} texels", own.width());
}
