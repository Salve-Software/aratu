//! A shelf of cards, each of which a scroll may stop at, and what a screen reader does there.

use aratu_shell::AccessAction;

use crate::host::access;
use crate::{Element, Headless, Insets, Signal, horizontal_scroll, row, signal, window_size};

const CARD: f32 = 300.0;
const GAP: f32 = 12.0;
const STEP: f32 = CARD + GAP;
const SIDE: f32 = 16.0;
const WIDTH: f32 = 390.0;

fn shelf_of(cards: u32) -> (Headless, Signal<f64>) {
    let position = signal(0.0);
    let app = Headless::new(WIDTH, 300.0, 1.0, move || {
        let shelf = horizontal_scroll().snap_every(STEP).gap(GAP);
        let shelf = shelf.content_insets(Insets::horizontal(SIDE));
        let card = |_| row().size(CARD, 200.0).shrink(0.0);
        shelf
            .fill()
            .position(position)
            .children((0..cards).map(card))
    });
    (app, position)
}

fn place_of(card: u32) -> f64 {
    f64::from(card as f32 * STEP - SIDE)
}

fn drag(app: &mut Headless, by: f32, seconds: f32) {
    let from = if by < 0.0 { WIDTH - 5.0 } else { 5.0 };
    app.drag([from, 100.0], [from + by, 100.0], seconds);
    app.settle();
}

#[test]
fn a_shelf_rests_at_the_card_that_is_nearest() {
    let (mut app, position) = shelf_of(10);
    drag(&mut app, -100.0, 2.0);
    assert_eq!(position.get(), place_of(0), "back from under half");
    drag(&mut app, -200.0, 2.0);
    assert_eq!(position.get(), place_of(1), "on from past half");
    drag(&mut app, 200.0, 2.0);
    assert_eq!(position.get(), place_of(0));
}

#[test]
fn a_short_throw_goes_a_card_on_and_a_long_one_past_some() {
    let (mut app, position) = shelf_of(10);
    drag(&mut app, -40.0, 0.05);
    assert_eq!(position.get(), place_of(1));
    drag(&mut app, -360.0, 0.05);
    let far = position.get();
    let card = (far + f64::from(SIDE)) / f64::from(STEP);
    assert!((3.0..=6.0).contains(&card), "card {card}");
    assert_eq!(card.fract(), 0.0, "at a card: {far}");
    drag(&mut app, 40.0, 0.05);
    assert_eq!(position.get(), far - f64::from(STEP), "a card back");
}

#[test]
fn the_last_card_rests_at_the_end() {
    let (mut app, position) = shelf_of(3);
    drag(&mut app, -380.0, 0.04);
    let end = 3.0 * STEP - GAP + SIDE - WIDTH;
    assert_eq!(position.get(), f64::from(end));
    drag(&mut app, 40.0, 0.05);
    assert_eq!(position.get(), place_of(1), "the one before it");
}

fn wide_shelf(position: Signal<f64>) -> Element {
    let width = || window_size()[0] * 0.8;
    let card = move |_| row().width(width).height(200.0).shrink(0.0);
    let shelf = horizontal_scroll().snap_every(width).fill();
    shelf.position(position).children((0..8).map(card))
}

#[test]
fn the_card_in_sight_stays_there_when_the_phone_turns() {
    let position = signal(960.0);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || wide_shelf(position));
    app.settle();
    for (width, place) in [(800.0, 1_920.0), (400.0, 960.0)] {
        app.set_size(width, 1_200.0 - width);
        app.settle();
        assert_eq!(position.get(), place, "the fourth of {width}");
    }
}

fn turn(app: &mut Headless, action: AccessAction) {
    let mut read = access::elements().into_iter();
    let list = read.find(|read| read.scroll.is_some());
    access::perform(list.expect("the shelf").id, action);
    app.settle();
}

#[test]
fn a_screen_reader_goes_whole_cards_and_pages_on() {
    let (mut app, position) = shelf_of(10);
    turn(&mut app, AccessAction::ScrollForward);
    assert_eq!(position.get(), place_of(1));
    drag(&mut app, -40.0, 0.05);
    turn(&mut app, AccessAction::ScrollBackward);
    assert_eq!(position.get(), place_of(1));

    let (small, paged) = (signal(0.0), signal(0.0));
    let mut app = Headless::new(400.0, 300.0, 1.0, move || {
        let card = |_| row().size(100.0, 100.0).shrink(0.0);
        let shelf = horizontal_scroll().snap_every(100.0).position(small);
        shelf.fill().children((0..20).map(card))
    });
    turn(&mut app, AccessAction::ScrollForward);
    assert_eq!(small.get(), 300.0, "as many as it has seen whole");

    let mut app = Headless::new(400.0, 300.0, 1.0, move || {
        let page = |_| row().size(400.0, 300.0).shrink(0.0);
        let pages = horizontal_scroll().paged().position(paged);
        pages.fill().children((0..5).map(page))
    });
    for place in [400.0, 800.0] {
        turn(&mut app, AccessAction::ScrollForward);
        assert_eq!(paged.get(), place);
    }
    turn(&mut app, AccessAction::ScrollBackward);
    assert_eq!(paged.get(), 400.0);
}
