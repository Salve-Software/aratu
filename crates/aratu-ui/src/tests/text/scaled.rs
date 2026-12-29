use std::time::{Duration, Instant};

use aratu_scene::{Rect, Scene};

use super::glyph_sizes;
use crate::host::flush;
use crate::{Signal, column, signal, text};

fn drawn_anew(scene: &mut Scene, before: &[(Rect, [u16; 2])]) -> Vec<(Rect, [u16; 2])> {
    flush::flush(scene, 200.0, 400.0, 2.0);
    std::thread::sleep(Duration::from_millis(150));
    let deadline = Instant::now() + Duration::from_secs(30);
    loop {
        flush::flush(scene, 200.0, 400.0, 2.0);
        let now = glyph_sizes(scene);
        if now != before || Instant::now() > deadline {
            return now;
        }
        std::thread::sleep(Duration::from_millis(2));
    }
}

fn grown_text(size: f32) -> (Scene, Signal<f32>) {
    let mut scene = Scene::new();
    let grown = signal(1.0_f32);
    let label = column()
        .child(text("Hi").font_size(size))
        .scale(move || grown.get());
    crate::mount(&mut scene, column().fill().child(label), 200.0, 400.0, 2.0);
    (scene, grown)
}

#[test]
fn a_text_that_came_to_rest_grown_is_drawn_as_fine_as_it_shows() {
    let (mut scene, grown) = grown_text(20.0);
    let before = glyph_sizes(&scene);
    assert_eq!(before.len(), 2);

    grown.set(2.0);
    let after = drawn_anew(&mut scene, &before);

    assert_eq!(after.len(), 2);
    for ((was, [w, h]), (now, [wide, tall])) in before.iter().zip(&after) {
        assert!(
            (now.x - was.x).abs() <= 0.5 && (now.w - was.w).abs() <= 0.5,
            "{was:?} {now:?}"
        );
        let ratio = f32::from(*tall) / f32::from(*h);
        assert!((1.8..=2.2).contains(&ratio), "twice as tall: {h} to {tall}");
        assert!(*wide > *w, "wider in the atlas: {w} to {wide}");
    }

    grown.set(1.0);
    let back = drawn_anew(&mut scene, &after);
    assert_eq!(back, before, "as it was once at its own size");
}

#[test]
fn a_text_that_grows_in_one_way_is_drawn_as_fine_as_that_way_shows() {
    for scale in [[2.0, 1.0], [1.0, 2.0], [-2.0, 0.5]] {
        let mut scene = Scene::new();
        let grown = signal([1.0_f32, 1.0]);
        let label = column()
            .child(text("Hi").font_size(20.0))
            .scale_axes(move || grown.get());
        crate::mount(&mut scene, column().fill().child(label), 200.0, 400.0, 2.0);
        let before = glyph_sizes(&scene);

        grown.set(scale);
        let after = drawn_anew(&mut scene, &before);

        for ((_, [_, h]), (_, [_, tall])) in before.iter().zip(&after) {
            let ratio = f32::from(*tall) / f32::from(*h);
            assert!((1.8..=2.2).contains(&ratio), "{scale:?}: {h} to {tall}");
        }
    }
}

#[test]
fn a_large_text_grown_far_is_drawn_no_finer_than_the_atlas_holds() {
    let (mut scene, grown) = grown_text(100.0);
    let before = glyph_sizes(&scene);

    grown.set(4.0);
    let after = drawn_anew(&mut scene, &before);

    let [(_, [_, h]), ..] = before[..] else {
        panic!("no glyph: {before:?}");
    };
    let [(_, [_, tall]), ..] = after[..] else {
        panic!("no glyph: {after:?}");
    };
    let ratio = f32::from(tall) / f32::from(h);
    assert!(
        (1.1..1.4).contains(&ratio),
        "256 pixels to the em of 200: {h} to {tall}"
    );
}
