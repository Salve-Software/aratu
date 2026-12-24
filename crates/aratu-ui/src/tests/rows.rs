use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::{Rect, Scene};

use super::panes::scrolled;
use super::{BLUE, GREEN, RED, quad_at};
use crate::host::{flush, gestures, mounting, scrolling};
use crate::{
    Element, Headless, Signal, batch, effect, list, measured_list, mount, row, signal, text,
    untrack,
};

fn striped(count: usize) -> Element {
    let stripe = |index: Signal<usize>| {
        row().background(move || {
            if index.get().is_multiple_of(2) {
                RED
            } else {
                GREEN
            }
        })
    };
    list(count, 30.0, stripe).fill()
}

#[test]
fn a_reactive_count_grows_from_zero_without_building_offscreen_rows() {
    let count = signal(0_usize);
    let built = Rc::new(Cell::new(0));
    let builds = Rc::clone(&built);
    let root = list(
        move || count.get(),
        30.0,
        move |_| {
            builds.set(builds.get() + 1);
            row().background(RED)
        },
    )
    .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    assert_eq!(built.get(), 0);
    count.set(2);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(built.get(), 2);
    assert!(scene.hit_test(50.0, 75.0).is_none());
    count.set(100_000);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(built.get(), 6, "four visible rows and two for overscan");
    assert_eq!(quad_at(&scene, 50.0, 75.0).1.fill, RED);
}

#[test]
fn a_scroll_request_uses_the_count_from_the_same_batch() {
    let count = signal(2_usize);
    let position = signal(0.0);
    let root = list(move || count.get(), 30.0, |_| row().background(RED))
        .position(position)
        .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    batch(|| {
        position.set(500.0);
        count.set(10);
    });
    assert_eq!(scrolled(&mut scene, 1), 200.0);
    assert_eq!(position.get(), 200.0);
    batch(|| {
        count.set(100);
        position.set(700.0);
    });
    assert_eq!(scrolled(&mut scene, 1), 700.0);
    assert_eq!(position.get(), 700.0);
}

#[test]
fn a_shrinking_list_clamps_its_position_with_gaps() {
    let count = signal(100_000_usize);
    let position = signal(0.0);
    let root = list(
        move || count.get(),
        30.0,
        |index| row().background(move || if index.get() == 3 { GREEN } else { RED }),
    )
    .gap(4.0)
    .position(position)
    .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    position.set(2_000_000.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    count.set(4);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 32.0);
    assert_eq!(quad_at(&scene, 50.0, 90.0).1.fill, GREEN);
    count.set(0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(position.get(), 0.0);
    assert!(scene.hit_test(50.0, 10.0).is_none());
    count.set(1);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(quad_at(&scene, 50.0, 10.0).1.fill, RED);
}

#[test]
fn shrinking_disposes_only_rows_past_the_new_count() {
    let count = signal(4_usize);
    let disposed = Rc::new(Cell::new(0));
    let cleanups = Rc::clone(&disposed);
    let root = list(
        move || count.get(),
        30.0,
        move |_| {
            let cleanups = Rc::clone(&cleanups);
            aratu_reactive::on_cleanup(move || cleanups.set(cleanups.get() + 1));
            row().background(BLUE)
        },
    )
    .fill();
    let mut scene = Scene::new();
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    count.set(2);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(disposed.get(), 2);
    assert_eq!(quad_at(&scene, 50.0, 50.0).1.fill, BLUE);
    assert!(scene.hit_test(50.0, 75.0).is_none());
    count.set(0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(disposed.get(), 4);
}

#[test]
fn a_list_mounts_only_the_rows_near_its_box() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, striped(1_000));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    assert_eq!(
        scene.layers()[1].quads.len(),
        6,
        "the four rows in the box and two past its end"
    );
    assert_eq!(
        quad_at(&scene, 50.0, 45.0).0,
        Rect::new(0.0, 30.0, 100.0, 30.0)
    );
    assert!(scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 1.0e9));
    assert_eq!(
        scrolled(&mut scene, 1),
        29_900.0,
        "as far as all the rows go"
    );
}

#[test]
fn list_rows_stay_inside_the_padding_of_the_list() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, striped(1_000).padding(16.0).gap(4.0));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    assert_eq!(
        quad_at(&scene, 50.0, 20.0).0,
        Rect::new(16.0, 16.0, 68.0, 30.0)
    );
    assert_eq!(
        quad_at(&scene, 50.0, 60.0).0,
        Rect::new(16.0, 50.0, 68.0, 30.0),
        "the gap is between the rows"
    );
}

#[test]
fn rows_that_scroll_out_come_back_showing_what_scrolled_in() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, striped(1_000));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 300.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    let (rect, style) = quad_at(&scene, 50.0, 15.0);
    assert_eq!(rect, Rect::new(0.0, 0.0, 100.0, 30.0), "the eleventh row");
    assert_eq!(style.fill, RED);
    assert_eq!(quad_at(&scene, 50.0, 45.0).1.fill, GREEN);
    let mounted = scene.layers()[1].quads.len();
    assert_eq!(mounted, 8, "two before the box, four in it, two after");

    scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 20_000.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(quad_at(&scene, 50.0, 5.0).1.fill, RED, "row 676");
    assert_eq!(quad_at(&scene, 50.0, 15.0).1.fill, GREEN, "row 677");
    assert_eq!(scene.layers()[1].quads.len(), mounted, "the same rows");
}

#[test]
fn a_tap_reaches_the_index_a_row_shows_now() {
    let mut scene = Scene::new();
    let tapped = Rc::new(Cell::new(usize::MAX));
    let rows = {
        let tapped = Rc::clone(&tapped);
        list(1_000, 30.0, move |index| {
            let tapped = Rc::clone(&tapped);
            row()
                .background(RED)
                .on_tap(move || tapped.set(index.get()))
        })
    };
    mounting::mount(&mut scene, rows.fill());
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 300.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    let node = gestures::handlers::tappable_at(&scene, 50.0, 45.0).expect("a row under the point");
    gestures::handlers::tap(node);

    assert_eq!(tapped.get(), 11);
}

#[test]
fn rows_stay_exact_twenty_million_points_down() {
    let mut scene = Scene::new();
    mounting::mount(&mut scene, striped(1_000_000));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    scrolling::scroll_at(&scene, 50.0, 50.0, 0.0, 20_000_000.0);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    let hit = scene.hit_test(50.0, 15.0).expect("row 666,667");
    let rect = scene[hit.layer].quads.rect(hit.quad).unwrap();
    let [_, offset] = scene[hit.layer].offset();
    assert_eq!(rect.y + offset, 10.0, "it starts 10 points into the box");
    assert!(rect.y.abs() < 70_000.0, "kept near the origin: {}", rect.y);
    assert_eq!(scene[hit.layer].quads.style(hit.quad).unwrap().fill, GREEN);
}

#[test]
fn a_row_is_used_again_for_others_of_its_kind_only() {
    let is_header = |index: usize| index.is_multiple_of(7);
    let (position, builds) = (signal(0.0), signal([0, 0]));
    let row_of = move |index: Signal<usize>| {
        let kind = is_header(index.get_untracked());
        builds.update(|builds| builds[usize::from(kind)] += 1);
        effect(move || assert_eq!(is_header(index.get()), kind));
        text(move || format!("{kind} {}", index.get()))
    };
    let root = move || {
        measured_list(10_000, 20.0, row_of)
            .kinds(is_header)
            .position(position)
    };
    let mut app = Headless::new(100.0, 200.0, 1.0, move || root().fill());
    for at in [30.0, 5_000.0, 5_100.0, 90_000.0, 0.0, 199_000.0] {
        position.set(at);
        app.settle();
        let first = app.read()[0].clone();
        let index: usize = first
            .split(' ')
            .next_back()
            .and_then(|at| at.parse().ok())
            .expect("a row");
        assert_eq!(first, format!("{} {index}", is_header(index)));
    }
    let [others, headers] = builds.get();
    assert!(
        headers <= 4 && others <= 16,
        "{headers} headers and {others} others"
    );
}

#[test]
fn a_row_that_is_of_another_kind_now_is_built_again() {
    let kinds = signal(vec![0, 0, 1, 0]);
    let builds = signal(0);
    let kind_of = move |index: usize| kinds.with(|kinds| kinds[index]);
    let row_of = move |index: Signal<usize>| {
        builds.update(|count| *count += 1);
        let kind = untrack(|| kind_of(index.get()));
        text(move || format!("{kind} at {}", index.get()))
    };
    let count = move || kinds.with(Vec::len);
    let mut app = Headless::new(100.0, 200.0, 1.0, move || {
        list(count, 20.0, row_of).kinds(kind_of).fill()
    });
    assert_eq!(app.read(), ["0 at 0", "0 at 1", "1 at 2", "0 at 3"]);
    kinds.set(vec![0, 1, 1, 0, 0]);
    app.settle();
    let mut now = app.read();
    now.sort_unstable_by_key(|row| row.chars().last());
    assert_eq!(now, ["0 at 0", "1 at 1", "1 at 2", "0 at 3", "0 at 4"]);
    assert_eq!(builds.get(), 5, "the one that was at 1 went to 4");
    kinds.set(vec![1]);
    app.settle();
    assert_eq!(app.read(), ["1 at 0"]);
}
