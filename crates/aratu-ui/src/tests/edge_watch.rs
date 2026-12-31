use std::time::Instant;

use aratu_scene::Scene;

use crate::host::{baking, flush, testing};
use crate::{Element, Rgba, Signal, effect, fling, list, mount, row, scroll, signal};

const TALL: f32 = 50.0;

fn flush(scene: &mut Scene) {
    flush::flush(scene, 300.0, 400.0, 1.0);
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    flush(&mut scene);
    scene
}

fn rows(count: Signal<usize>) -> Element {
    let row = |_| row().height(TALL).background(Rgba::BLACK);
    list(move || count.get(), TALL, row).fill()
}

#[test]
fn a_signal_tells_whether_an_end_is_near() {
    let (position, is_at_start, is_near_end) = (signal(0.0), signal(false), signal(true));
    let list = rows(signal(20)).position(position);
    let mut scene = open(
        list.near_start(0.0, is_at_start)
            .near_end(100.0, is_near_end),
    );
    let mut told = |to: f64| {
        position.set(to);
        flush(&mut scene);
        (is_at_start.get(), is_near_end.get())
    };
    assert_eq!(told(0.0), (true, false));
    assert_eq!(told(1.0), (false, false));
    assert_eq!(told(499.0), (false, false));
    assert_eq!(told(500.0), (false, true));
    assert_eq!(told(f64::INFINITY), (false, true));
    assert_eq!(told(0.0), (true, false));
}

#[test]
fn content_that_fits_is_near_both_ends() {
    let (is_at_start, is_at_end) = (signal(false), signal(false));
    let small = row().height(100.0).background(Rgba::BLACK);
    let element = scroll().fill().child(small);
    open(
        element
            .near_start(0.0, is_at_start)
            .near_end(0.0, is_at_end),
    );
    assert!(is_at_start.get() && is_at_end.get());
}

#[test]
fn the_end_is_far_again_once_rows_come() {
    let (count, position, is_at_end) = (signal(20), signal(f64::INFINITY), signal(false));
    let list = rows(count).position(position);
    let mut scene = open(list.near_end(0.0, is_at_end));
    assert!(is_at_end.get());
    count.set(21);
    flush(&mut scene);
    assert!(!is_at_end.get());

    let list = rows(count).stick_to_end().near_end(0.0, is_at_end);
    let mut scene = open(list);
    assert!(is_at_end.get());
    count.set(40);
    flush(&mut scene);
    assert!(is_at_end.get(), "it goes along");
}

#[test]
fn what_loads_rows_as_the_end_comes_near_loads_no_more_than_it_needs() {
    let (count, position, is_near) = (signal(40), signal(0.0), signal(false));
    effect(move || {
        if is_near.get() {
            count.update(|count| *count += 40);
        }
    });
    let list = rows(count).position(position).near_end(800.0, is_near);
    let mut scene = open(list);
    assert_eq!(count.get(), 40, "it opens far from its end");
    for shown in [40, 80, 120] {
        position.set(f64::from(TALL) * shown as f64 - 400.0);
        flush(&mut scene);
        assert_eq!((count.get(), is_near.get()), (shown + 40, false));
    }
}

#[test]
fn a_glide_wakes_the_app_as_it_passes_and_not_before() {
    let (position, is_near) = (signal(0.0), signal(false));
    let content = (0..200).map(|_| row().height(TALL).shrink(0.0).background(Rgba::BLACK));
    let element = scroll().fill().position(position).children(content);
    let mut scene = open(element.near_start(500.0, is_near));
    assert!(is_near.get());
    let told = signal(0);
    effect(move || {
        is_near.get();
        told.set_untracked(told.get_untracked() + 1);
    });

    fling(position, 6_000.0);
    testing::coast(0.0);
    assert!(baking::bake(&mut scene));
    let mut wakes = 0;
    while baking::is_baked() {
        let now = Instant::now();
        let due = testing::next_glide_event().expect("something is on its way");
        testing::pass(due.saturating_duration_since(now));
        baking::update_signals(Instant::now());
        let passed = position.get() > 500.0;
        flush(&mut scene);
        assert_eq!(is_near.get(), !passed, "at {}", position.get());
        wakes += 1;
        assert!(wakes < 20, "it never ends");
    }
    assert!(position.get() > 2_000.0, "{}", position.get());
    assert_eq!(told.get(), 2, "as it was and as it passed");
    assert!(wakes <= 3, "{wakes} wakes");
}
