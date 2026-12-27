use std::time::Instant;

use aratu_scene::Scene;

use crate::clock;
use crate::host::wishes::wishes;
use crate::host::{baking, flush, testing};
use crate::{
    Element, Headless, Rgba, Signal, Stack, column, effect, element_ref, fling, mount, row, scroll,
    show, signal, stack, text,
};

const VIEW: [f32; 2] = [200.0, 400.0];
const TALL: f32 = 100.0;

fn box_of(height: f32) -> Element {
    row().height(height).shrink(0.0).background(Rgba::BLACK)
}

fn film_in(content: impl FnOnce(Element) -> Element, part: f32) -> (Signal<bool>, Element) {
    let film = element_ref();
    let is_in_sight = film.in_sight(part);
    (is_in_sight, content(box_of(TALL).reference(film)))
}

#[test]
fn an_element_tells_how_much_of_it_is_in_sight_as_it_scrolls() {
    let (position, told) = (signal(0.0), signal(None));
    let mut app = Headless::new(VIEW[0], VIEW[1], 2.0, move || {
        let film = element_ref();
        told.set(Some([0.0, 0.5, 1.0].map(|part| film.in_sight(part))));
        let content = [box_of(500.0), box_of(TALL).reference(film), box_of(900.0)];
        scroll().fill().position(position).children(content)
    });
    let mut at = |to: f64| {
        position.set(to);
        app.settle();
        told.get().expect("three signals").map(Signal::get)
    };
    assert_eq!(at(0.0), [false; 3], "100 points below the window");
    assert_eq!(at(100.0), [false; 3], "it touches the edge");
    assert_eq!(at(101.0), [true, false, false]);
    assert_eq!(at(149.0), [true, false, false]);
    assert_eq!(at(150.0), [true, true, false]);
    assert_eq!(at(200.0), [true; 3]);
    assert_eq!(at(500.0), [true; 3]);
    assert_eq!(at(551.0), [true, false, false], "past the top");
    assert_eq!(at(600.0), [false; 3]);
}

#[test]
fn what_a_box_cuts_off_is_not_in_sight() {
    let (is_in_sight, page) = film_in(
        |film| {
            let window = column().height(40.0).clip().child(film);
            column().fill().child(window)
        },
        0.5,
    );
    let _app = Headless::new(VIEW[0], VIEW[1], 1.0, move || page);
    assert!(!is_in_sight.get(), "40 of its 100 points show");
}

#[test]
fn an_element_that_is_gone_or_under_another_screen_is_not_in_sight() {
    let (is_shown, told) = (signal(true), signal(None));
    let screens = Stack::new(0);
    let mut app = Headless::new(VIEW[0], VIEW[1], 1.0, move || {
        stack(screens, move |screen: i32| {
            if screen > 0 {
                return column().fill().child(text("Another screen"));
            }
            let film = element_ref();
            told.set(Some(film.in_sight(0.0)));
            let film = move || box_of(TALL).reference(film);
            column().fill().child(show(is_shown, film))
        })
    });
    let is_in_sight = told.get().expect("a signal");
    assert!(is_in_sight.get());
    is_shown.set(false);
    app.settle();
    assert!(!is_in_sight.get(), "it is gone");
    is_shown.set(true);
    app.settle();
    assert!(is_in_sight.get());
    screens.push(1);
    app.settle();
    assert!(!is_in_sight.get(), "another screen is over it");
    app.go_back();
    app.settle();
    assert!(is_in_sight.get());
}

#[test]
fn an_element_that_does_not_move_is_told_of_once() {
    let (count, position, told) = (signal(0), signal(0.0), signal(None));
    let mut app = Headless::new(VIEW[0], VIEW[1], 1.0, move || {
        let film = element_ref();
        let is_in_sight = film.in_sight(0.0);
        told.set(Some(is_in_sight));
        effect(move || {
            is_in_sight.get();
            count.set_untracked(count.get_untracked() + 1);
        });
        let content = [box_of(TALL).reference(film), box_of(900.0)];
        scroll().fill().position(position).children(content)
    });
    for to in [10.0, 20.0, 30.0] {
        position.set(to);
        app.settle();
    }
    assert!(told.get().expect("a signal").get());
    assert_eq!(count.get(), 2, "as it was made, and as it was laid out");
}

fn flush(scene: &mut Scene) {
    flush::flush(scene, VIEW[0], VIEW[1], 1.0);
}

#[test]
fn a_glide_wakes_the_app_as_an_element_comes_and_as_it_leaves() {
    let position = signal(0.0);
    let (is_in_sight, list) = film_in(
        |film| {
            let content = [box_of(1_000.0), film, box_of(20_000.0)];
            scroll().fill().position(position).children(content)
        },
        0.5,
    );
    let mut now = Instant::now();
    clock::set_override(Some(now));
    let mut scene = Scene::new();
    mount(&mut scene, list, VIEW[0], VIEW[1], 1.0);
    flush(&mut scene);
    assert!(!is_in_sight.get());

    fling(position, 6_000.0);
    testing::coast(0.0);
    assert!(baking::bake(&mut scene));
    let mut wakes = Vec::new();
    while baking::is_baked() {
        let due = wishes().next_call.expect("something is on its way");
        now = now.max(due);
        clock::set_override(Some(now));
        baking::update_signals(now);
        let was_seen = is_in_sight.get();
        flush(&mut scene);
        if is_in_sight.get() != was_seen {
            wakes.push((position.get(), is_in_sight.get()));
        }
        assert!(wakes.len() < 20, "it never ends");
    }
    clock::set_override(None);
    let [(came, true), (left, false)] = wakes[..] else {
        panic!("it comes and leaves: {wakes:?}");
    };
    assert!(
        (650.0..720.0).contains(&came),
        "half of it shows from 650: {came}"
    );
    assert!((1_050.0..1_120.0).contains(&left), "until 1,050: {left}");
    assert!(position.get() > 2_000.0, "{}", position.get());
}
