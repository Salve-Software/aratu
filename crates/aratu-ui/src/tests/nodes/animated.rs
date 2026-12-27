//! What an element does by itself, as a flight or the spring of its layout, goes on when it is
//! described again, and ends with it.

use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::{Rect, Scene};

use super::super::shared_elements::boxes;
use super::super::{BLUE, GREEN, RED, quad_at};
use super::{VIEW, flush, screen};
use crate::host::baking;
use crate::{
    Element, Headless, Node, Rgba, Spring, Transition, animation, column, effect, element_ref,
    mount, show, signal,
};

const FRAME: f64 = 1.0 / 60.0;

fn places(app: &Headless, color: Rgba) -> Vec<Rect> {
    let shown = boxes(app.scene(), color);
    shown.iter().map(|(_, place)| *place).collect()
}

fn place(app: &Headless, color: Rgba) -> Rect {
    let places = places(app, color);
    assert_eq!(places.len(), 1, "one shows: {places:?}");
    places[0]
}

fn square(x: f32, y: f32, side: f32) -> Rect {
    Rect::new(x, y, side, side)
}

fn plain(place: Rect, color: Rgba) -> Element {
    let sized = column().absolute().left(place.x).top(place.y);
    sized.size(place.w, place.h).background(color)
}

fn shared(key: u32, place: Rect, color: Rgba) -> Element {
    plain(place, color).shared_element(move || key, Spring::default())
}

#[test]
fn a_flight_goes_on() {
    let (mut app, all) = screen();
    let (from, to) = (square(10.0, 300.0, 40.0), square(100.0, 100.0, 200.0));
    all.append(Node::new(shared(7, from, RED)));
    app.settle();
    let large = Node::new(shared(7, to, RED));
    all.append(large);
    app.advance(4.0 * FRAME);
    let on_its_way = place(&app, RED);
    assert!(on_its_way.x > from.x + 1.0 && on_its_way.x < to.x - 1.0);
    large.describe(shared(7, to, RED));
    app.advance(FRAME);
    let next = place(&app, RED);
    assert!(next.x > on_its_way.x && next.x < to.x - 1.0, "{next:?}");
    app.settle();
    assert_eq!(place(&app, RED), to);
}

#[test]
fn another_key_takes_the_place_of_the_one_before() {
    let (mut app, all) = screen();
    let [one, other] = [10.0, 60.0].map(|x| square(x, 300.0, 40.0));
    let to = square(100.0, 100.0, 200.0);
    all.append(Node::new(shared(1, one, BLUE)));
    all.append(Node::new(shared(2, other, BLUE)));
    let large = Node::new(shared(1, to, RED));
    all.append(large);
    app.settle();
    assert_eq!(places(&app, BLUE), [other]);
    large.describe(shared(2, to, RED));
    app.settle();
    assert_eq!((places(&app, BLUE), place(&app, RED)), (vec![one], to));
}

#[test]
fn an_element_becomes_shared_and_stops_being() {
    let (mut app, all) = screen();
    let (from, to) = (square(10.0, 300.0, 40.0), square(100.0, 100.0, 200.0));
    all.append(Node::new(shared(1, from, BLUE)));
    let large = Node::new(plain(to, RED));
    all.append(large);
    app.settle();
    assert_eq!((place(&app, BLUE), place(&app, RED)), (from, to));
    large.describe(shared(1, to, RED));
    app.advance(4.0 * FRAME);
    let on_its_way = place(&app, RED);
    assert!(on_its_way.x > from.x + 1.0 && on_its_way.x < to.x - 1.0);
    assert!(places(&app, BLUE).is_empty());
    large.describe(plain(to, RED));
    app.settle();
    assert_eq!((place(&app, BLUE), place(&app, RED)), (from, to));
}

#[test]
fn the_spring_of_a_layout_goes_on_or_stops() {
    let (mut app, all) = screen();
    let (small, large) = (square(0.0, 0.0, 50.0), square(100.0, 100.0, 200.0));
    let springing = |place| plain(place, RED).animate_layout(Spring::default());
    let card = Node::new(springing(small));
    all.append(card);
    app.settle();
    card.describe(springing(large));
    app.advance(4.0 * FRAME);
    let on_its_way = place(&app, RED);
    assert!(on_its_way.w > 51.0 && on_its_way.w < 199.0);
    card.describe(springing(large));
    app.advance(FRAME);
    let next = place(&app, RED);
    assert!(next.w > on_its_way.w && next.w < 199.0);
    card.describe(plain(large, RED));
    app.settle();
    assert_eq!(place(&app, RED), large);
}

#[test]
fn what_animates_it_does_not_end_with_the_effect_that_described_it() {
    let (mut app, all) = screen();
    let side = signal(50.0_f32);
    let card = Node::new(plain(square(0.0, 0.0, 50.0), RED));
    all.append(card);
    effect(move || {
        let place = square(0.0, 0.0, side.get());
        card.describe(shared(1, place, RED));
    });
    app.settle();
    for wanted in [100.0, 200.0, 120.0] {
        side.set(wanted);
        app.advance(4.0 * FRAME);
        assert_ne!(place(&app, RED).w, wanted, "on its way");
    }
    app.settle();
    assert_eq!(place(&app, RED), square(0.0, 0.0, 120.0));
}

#[test]
fn it_does_not_end_with_the_row_that_made_the_element() {
    let (mut app, all) = screen();
    let (is_open, kept) = (signal(true), Rc::new(Cell::new(None)));
    let known = Rc::clone(&kept);
    let make = move || {
        let place = square(0.0, 0.0, 50.0);
        Node::new(plain(place, RED).animate_layout(Spring::default()))
    };
    let view = move || {
        let card = known.get().unwrap_or_else(make);
        known.set(Some(card));
        column().fill().node(card)
    };
    all.append(Node::new(show(move || is_open.get(), view)));
    app.settle();
    is_open.set(false);
    app.settle();
    is_open.set(true);
    app.settle();
    let card: Node = kept.get().expect("made the first time");
    card.set_layout(|style| style.width(150.0));
    app.advance(4.0 * FRAME);
    let on_its_way = place(&app, RED);
    assert!(on_its_way.w > 51.0 && on_its_way.w < 149.0);
    app.settle();
    assert_eq!(place(&app, RED), Rect::new(0.0, 0.0, 150.0, 50.0));
}

#[test]
fn what_is_on_its_way_out_goes_with_what_is_removed() {
    for goes_with_all in [false, true] {
        let (mut app, all) = screen();
        let is_open = signal(true);
        let note = || plain(square(10.0, 10.0, 40.0), RED).transition(Transition::fade());
        let (shown, holder) = (Node::new(show(is_open, note)), Node::new(column()));
        holder.append(shown);
        all.append(holder);
        app.settle();
        is_open.set(false);
        app.advance(4.0 * FRAME);
        assert_eq!(places(&app, RED).len(), 1, "it fades");
        (if goes_with_all { holder } else { shown }).remove();
        app.settle();
        assert!(places(&app, RED).is_empty(), "with all: {goes_with_all}");
    }
}

#[test]
fn what_a_box_that_sprang_gets_later_is_painted_in_its_order() {
    let (mut app, all) = screen();
    let springing = |place| plain(place, BLUE).animate_layout(Spring::default());
    let card = Node::new(springing(square(0.0, 0.0, 50.0)));
    let (inner, picture) = (Node::new(column().size(20.0, 20.0)), Node::new(column()));
    card.append(inner);
    card.append(picture);
    all.append(card);
    app.settle();
    card.describe(springing(square(0.0, 0.0, 200.0)));
    app.advance(4.0 * FRAME);
    inner.set_background(RED);
    app.advance(FRAME);
    assert_eq!(place(&app, RED), square(0.0, 0.0, 20.0));
    app.settle();
    let on_top = |app: &Headless| quad_at(app.scene(), 10.0, 10.0).1.fill;
    assert_eq!(on_top(&app), RED);
    card.set_background(Rgba::TRANSPARENT);
    app.settle();
    card.set_background(GREEN);
    app.settle();
    assert_eq!(on_top(&app), RED);
}

#[test]
fn the_one_in_front_is_the_last_of_the_tree_wherever_it_moved() {
    let (mut app, all) = screen();
    let [low, high] = [300.0, 0.0].map(|y| square(10.0, y, 40.0));
    let one = Node::new(shared(1, low, BLUE));
    let other = Node::new(shared(1, high, RED));
    all.append(one);
    all.append(other);
    app.settle();
    assert_eq!((places(&app, BLUE), place(&app, RED)), (vec![], high));
    all.append(one);
    app.settle();
    assert_eq!((place(&app, BLUE), places(&app, RED)), (low, vec![]));
}

#[test]
fn one_that_waits_does_not_take_the_place_of_another() {
    let (mut app, all) = screen();
    let [low, high] = [300.0, 0.0].map(|y| square(10.0, y, 40.0));
    let is_open = signal(true);
    let card = Node::new(shared(1, high, RED));
    all.append(Node::new(shared(1, low, BLUE)));
    let view = move || column().absolute().inset(0.0).node(card);
    all.append(Node::new(show(move || is_open.get(), view)));
    app.settle();
    assert_eq!((places(&app, BLUE), place(&app, RED)), (vec![], high));
    is_open.set(false);
    app.advance(4.0 * FRAME);
    let on_its_way = place(&app, BLUE);
    assert!(on_its_way.y > high.y + 1.0 && on_its_way.y < low.y - 1.0);
    app.settle();
    assert_eq!((place(&app, BLUE), places(&app, RED)), (low, vec![]));
    is_open.set(true);
    app.advance(4.0 * FRAME);
    let on_its_way = place(&app, RED);
    assert!(on_its_way.y > high.y + 1.0 && on_its_way.y < low.y - 1.0);
    app.settle();
    assert_eq!((places(&app, BLUE), place(&app, RED)), (vec![], high));
}

fn fading(content: Node) -> Element {
    let note = column().size(50.0, 50.0).node(content);
    note.transition(Transition::fade())
}

#[test]
fn a_shared_element_that_was_taken_elsewhere_no_longer_goes_with_what_it_was_in() {
    let (mut app, all) = screen();
    let (small, large) = (square(10.0, 300.0, 40.0), square(100.0, 100.0, 200.0));
    let (front, is_open) = (Node::new(shared(7, large, RED)), signal(true));
    all.append(Node::new(shared(7, small, RED)));
    all.append(Node::new(show(is_open, move || fading(front))));
    app.settle();
    let elsewhere = Node::new(column());
    all.append(elsewhere);
    elsewhere.append(front);
    app.settle();
    is_open.set(false);
    for _ in 0..20 {
        app.advance(FRAME);
        assert_eq!(place(&app, RED), large);
    }
}

#[test]
fn a_shared_element_does_not_read_what_ended_with_what_it_was_in() {
    let (mut app, all) = screen();
    let [is_open, is_page] = [(); 2].map(|()| signal(true));
    let (small, large) = (square(10.0, 300.0, 40.0), square(100.0, 100.0, 200.0));
    let front = Node::new(shared(7, large, RED));
    let note = Node::new(show(is_open, move || fading(front)));
    all.append(Node::new(shared(7, small, RED)));
    all.append(Node::new(show(is_page, move || fading(note))));
    app.settle();
    is_open.set(false);
    app.settle();
    is_page.set(false);
    app.settle();
    assert_eq!(place(&app, RED), small);
}

#[test]
fn a_spring_that_a_track_plays_goes_on() {
    let mut scene = Scene::new();
    let all = element_ref();
    let root = column().fill().reference(all);
    mount(&mut scene, root, VIEW.0, VIEW.1, 1.0);
    let springing = |place| plain(place, RED).animate_layout(Spring::default());
    let large = square(100.0, 100.0, 200.0);
    let card = Node::new(springing(square(0.0, 0.0, 50.0)));
    all.node().expect("it is mounted").append(card);
    flush(&mut scene);
    card.describe(springing(large));
    flush(&mut scene);
    animation::advance(0.05);
    flush(&mut scene);
    assert!((0..4).any(|_| baking::bake(&mut scene)), "on a track");
    card.describe(springing(large));
    flush(&mut scene);
    assert!(animation::needs_frames(), "the app moves it again");
    while animation::advance(0.05) {
        flush(&mut scene);
    }
    flush(&mut scene);
    let shown = boxes(&scene, RED);
    assert_eq!(shown[0].1, large);
}
