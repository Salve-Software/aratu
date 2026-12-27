//! Images that move. Theirs is a red square, which has a blue quarter for 50 ms, and then a green
//! pixel in its first corner.

use std::sync::Arc;
use std::time::{Duration, Instant};

use aratu_scene::{Image, Scene};

use super::png;
use crate::host::flush;
use crate::host::pictures::decoded::images_in_use;
use crate::host::wishes::wishes;
use crate::{
    AppState, Element, Headless, ImageSource, Stack, column, image, row, scroll, show, signal,
    stack, text,
};

const APNG: &[u8] = include_bytes!("../../../../aratu-image/tests/fixtures/moving.png");
#[cfg(target_vendor = "apple")]
const GIF: &[u8] = include_bytes!("../../../../aratu-image/tests/fixtures/moving.gif");
#[cfg(target_vendor = "apple")]
const WEBP: &[u8] = include_bytes!("../../../../aratu-image/tests/fixtures/moving.webp");

const RED: [u8; 4] = [220, 30, 30, 255];
const BLUE: [u8; 4] = [30, 30, 220, 255];
const GREEN: [u8; 4] = [30, 200, 30, 255];
const FIRST: [[u8; 4]; 2] = [RED, RED];
const SECOND: [[u8; 4]; 2] = [RED, BLUE];
const THIRD: [[u8; 4]; 2] = [GREEN, RED];

fn boat(file: impl Into<ImageSource>) -> Element {
    image(file.into()).size(80.0, 80.0)
}

fn open(root: impl FnOnce() -> Element) -> Headless {
    let mut app = Headless::new(100.0, 100.0, 1.0, root);
    app.settle();
    app
}

fn pixel(picture: &Image, [x, y]: [u32; 2]) -> [u8; 4] {
    let at = ((y * picture.width() + x) * 4) as usize;
    picture.pixels()[at..at + 4].try_into().expect("a pixel")
}

// Near the first corner of the image, and near the last.
fn corners(app: &mut Headless) -> [[u8; 4]; 2] {
    let picture = app.picture();
    [[2, 2], [77, 77]].map(|place| pixel(&picture, place))
}

fn is_at_rest() -> bool {
    wishes().next_call.is_none()
}

#[test]
fn an_image_moves_by_the_clock() {
    let files = [
        APNG,
        #[cfg(target_vendor = "apple")]
        GIF,
        #[cfg(target_vendor = "apple")]
        WEBP,
    ];
    for file in files {
        let mut app = open(move || boat(file));
        for _ in 0..2 {
            for (frame, lasts) in [(FIRST, 0.1), (SECOND, 0.05), (THIRD, 0.1)] {
                assert_eq!(corners(&mut app), frame, "in {}", file.len());
                app.advance(lasts);
            }
        }
    }
}

#[test]
fn the_app_sleeps_from_one_frame_to_the_next() {
    let _app = open(|| boat(APNG));
    let now = crate::now();
    let next = wishes().next_call.expect("a frame that is due");
    assert_eq!((next - now).as_millis(), 100);
    assert!(!wishes().needs_frame);
}

#[test]
fn an_image_that_does_not_move_asks_for_nothing() {
    let _app = open(|| boat(png(8, 8)));
    assert!(is_at_rest());
}

#[test]
fn an_image_out_of_sight_rests() {
    let place = signal(0.0_f64);
    let mut app = open(move || {
        let below = row().size(80.0, 2_000.0);
        let list = scroll().fill().position(place);
        list.child(column().child(boat(APNG)).child(below))
    });
    app.advance(0.1);
    assert_eq!(corners(&mut app), SECOND);
    for far in [90.0, 1_500.0] {
        place.set(far);
        app.advance(0.01);
        assert!(is_at_rest(), "at {far}");
        app.advance(3.0);
        place.set(0.0);
        app.advance(0.01);
        assert_eq!(corners(&mut app), SECOND, "as it was before {far}");
    }
    app.advance(0.05);
    assert_eq!(corners(&mut app), THIRD);
}

#[test]
fn an_image_rests_while_the_app_is_out_of_sight() {
    let mut app = open(|| boat(APNG));
    app.advance(0.1);
    app.set_app_state(AppState::Inactive);
    assert!(!is_at_rest(), "it is still seen");
    app.set_app_state(AppState::Hidden);
    app.advance(5.0);
    assert!(is_at_rest());
    app.set_app_state(AppState::Active);
    assert_eq!(corners(&mut app), SECOND);
    app.advance(0.06);
    assert_eq!(corners(&mut app), THIRD);
}

#[test]
fn an_image_under_another_screen_rests() {
    let mut app = open(|| {
        let screens = Stack::new(false);
        stack(screens, move |is_over| {
            if is_over {
                return column().fill().child(text("Over"));
            }
            column()
                .fill()
                .child(boat(APNG))
                .on_tap(move || screens.push(true))
        })
    });
    app.advance(0.1);
    assert_eq!(corners(&mut app), SECOND);
    app.tap_at(50.0, 50.0);
    app.settle();
    assert!(is_at_rest(), "nobody sees it");
    app.go_back();
    app.settle();
    assert!(!is_at_rest());
}

#[test]
fn an_image_that_is_clear_rests() {
    let opacity = signal(1.0_f32);
    let mut app = open(move || boat(APNG).opacity(opacity));
    assert!(!is_at_rest());
    opacity.set(0.0);
    app.advance(0.01);
    assert!(is_at_rest());
}

#[test]
fn elements_with_the_same_image_show_the_same_frame() {
    let mut app = open(|| {
        let small = || image(APNG).size(40.0, 40.0);
        column().child(small()).child(small())
    });
    assert_eq!(images_in_use(), 1);
    app.advance(0.1);
    let picture = app.picture();
    let ends = [[38, 38], [38, 78]].map(|place| pixel(&picture, place));
    assert_eq!(ends, [BLUE, BLUE]);
    assert_eq!(app.scene().images.len(), 1, "without the frames before");
}

#[test]
fn what_an_image_keeps_to_move_counts_among_the_spares() {
    let is_shown = signal(true);
    let mut large = APNG.to_vec();
    large.extend(vec![0; 17 << 20]);
    let large: Arc<[u8]> = large.into();
    let mut app = open(move || {
        let files = [ImageSource::Bytes(large), ImageSource::Static(APNG)];
        let boats = files.map(|file| show(is_shown, move || boat(file.clone())));
        column().children(boats)
    });
    assert_eq!(app.scene().images.len(), 2);
    is_shown.set(false);
    app.settle();
    assert_eq!(app.scene().images.len(), 1, "a file of 17 MB does not wait");
}

#[test]
fn an_image_that_plays_once_stays_at_its_last_frame() {
    let times = APNG.windows(4).position(|name| name == b"acTL");
    let times = times.expect("how many times it plays") + 8;
    let mut once = APNG.to_vec();
    once[times..times + 4].copy_from_slice(&[0, 0, 0, 1]);
    let once: Arc<[u8]> = once.into();
    let mut app = open(move || boat(once));
    app.advance(0.2);
    assert_eq!(corners(&mut app), THIRD);
    assert!(is_at_rest(), "nothing comes after it");
    app.advance(1.0);
    assert_eq!(corners(&mut app), THIRD);
}

#[test]
fn the_next_frame_is_decoded_by_a_worker_while_one_shows() {
    let mut scene = Scene::new();
    crate::mount(&mut scene, boat(APNG), 100.0, 100.0, 1.0);
    let began = Instant::now();
    let mut seen: Vec<Vec<u8>> = Vec::new();
    while seen.len() < 5 && began.elapsed() < Duration::from_secs(20) {
        flush::flush(&mut scene, 100.0, 100.0, 1.0);
        let shown = super::pictures(&scene)
            .first()
            .map(|(_, style)| style.image());
        if let Some((_, image)) = shown.and_then(|slot| scene.images.slot(slot)) {
            let pixels = image.pixels();
            let ends = [&pixels[..4], &pixels[pixels.len() - 4..]].concat();
            if seen.last() != Some(&ends) {
                seen.push(ends);
            }
        }
        let next = wishes()
            .next_call
            .map(|next| next.saturating_duration_since(Instant::now()));
        std::thread::sleep(next.unwrap_or(Duration::from_millis(1)));
    }
    let frames = [FIRST, SECOND, THIRD, FIRST, SECOND].map(|ends| ends.concat());
    assert_eq!(seen, frames);
}
