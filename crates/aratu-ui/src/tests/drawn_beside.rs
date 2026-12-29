//! What is drawn anew beside what only moves, by one signal: the compositor plays it all for as long as the
//! drawing stays as it is.

use std::cell::Cell;
use std::rc::Rc;

use aratu_vector::{Affine, Drawing, Item, Paint, Shape, parse_path};

use crate::canvas::Sketch;
use crate::{
    Curve, Element, Headless, ImageSource, Rgba, Signal, animate, animation, column, image, repeat,
    row, show, signal,
};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: [u8; 4] = [0, 0, 255, 255];
const FRAME: f64 = 1.0 / 120.0;

fn bar(height: f32) -> Sketch {
    let mut steps = Vec::new();
    parse_path("M0 0H10V1H0Z", &mut steps);
    let bar = Shape {
        steps,
        map: Affine([1.0, 0.0, 0.0, height, 0.0, 0.0]),
        stroke: None,
        even_odd: false,
        paint: Paint::Color([0, 0, 255]),
        opacity: 1.0,
    };
    let drawing = Drawing {
        size: [10.0, 40.0],
        items: vec![Item::Shape(bar)],
        ..Drawing::default()
    };
    Sketch::drawn(drawing, [10.0, 40.0])
}

// A bar that is a point high until `time` is so far, and then grows by 60 points for each unit.
fn growing(time: Signal<f32>, from: f32, draws: &Rc<Cell<u32>>) -> Element {
    let height = move || 1.0 + 60.0 * (time.get() - from).max(0.0);
    let (shown, draws) = (Rc::new(Cell::new(0.0)), Rc::clone(draws));
    let last = Rc::clone(&shown);
    let source = move || {
        shown.set(height());
        draws.set(draws.get() + 1);
        ImageSource::Drawing(bar(height()))
    };
    let bar = image(source).alike_while(move || height() == last.get());
    bar.size(10.0, 40.0)
}

fn sliding(time: Signal<f32>) -> Element {
    let card = row().size(20.0, 20.0).background(RED);
    card.offset(move || [time.get() * 60.0, 0.0])
}

struct Page {
    app: Headless,
    time: Signal<f32>,
    draws: Rc<Cell<u32>>,
}

fn page(from: f32) -> Page {
    let (time, draws) = (signal(0.0), Rc::new(Cell::new(0)));
    let drawn = Rc::clone(&draws);
    let app = Headless::new(80.0, 60.0, 1.0, move || {
        let bar = growing(time, from, &drawn);
        column().fill().child(sliding(time)).child(bar)
    });
    Page { app, time, draws }
}

impl Page {
    // Where the card begins, and how far down the bar goes.
    fn seen(&mut self) -> [usize; 2] {
        let picture = self.app.picture();
        let texel = |x: usize, y: usize| {
            let at = (y * picture.width() as usize + x) * 4;
            <[u8; 4]>::try_from(&picture.pixels()[at..at + 4]).expect("four channels")
        };
        let card = (0..80).position(|x| texel(x, 10) == RED.0);
        let bar = (20..60).take_while(|y| texel(5, *y) == BLUE).count();
        [card.expect("the card"), bar]
    }
}

#[test]
fn the_app_sleeps_until_the_drawing_changes_and_then_all_goes_on_in_step() {
    let mut page = page(0.5);
    animate(page.time, 1.0, (2.0, Curve::LINEAR));
    assert!(!page.app.needs_frames(), "for now it only moves");
    page.app.play(0.75);
    let drawn = page.draws.get();
    assert!(drawn <= 3, "{drawn} times before the compositor took over");
    assert!(!animation::needs_frames());
    let [card, bar] = page.seen();
    assert!((22..=23).contains(&card), "{card}");
    assert_eq!(bar, 1);

    page.app.play(0.75);
    assert!(animation::needs_frames(), "the bar grows");
    let [card, bar] = page.seen();
    assert!((44..=45).contains(&card), "{card}");
    assert!((15..=16).contains(&bar), "{bar}");
    let drawn = page.draws.get();
    assert!((50..=75).contains(&drawn), "{drawn} for half a second");
    page.app.play(1.0);
    assert_eq!(page.seen(), [60, 31]);
}

#[test]
fn a_loop_sleeps_as_long_as_it_can_in_each_turn() {
    let mut page = page(0.5);
    repeat(page.time, 1.0, 3.0);
    let mut asleep = Vec::new();
    for _ in 0..90 {
        page.app.play(0.1);
        asleep.push(!animation::needs_frames());
    }
    let turn = &asleep[30..60];
    assert_eq!(&asleep[60..90], turn, "every turn is as the one before");
    let count = turn.iter().filter(|is_asleep| **is_asleep).count();
    assert!((12..=16).contains(&count), "{turn:?}");
}

#[test]
fn a_loop_that_draws_nothing_anew_is_sent_once() {
    let mut page = page(2.0);
    repeat(page.time, 1.0, 1.0);
    page.app.play(20.0);
    assert!(page.draws.get() <= 3, "{}", page.draws.get());
    let track = |app: &Headless| {
        let mut layers = app.scene().layers().iter();
        layers.find_map(|layer| layer.track().cloned())
    };
    let sent = track(&page.app).expect("a track");
    assert!(sent.repeats());
    page.app.play(20.0);
    let later = track(&page.app).expect("a track");
    assert!(later.is_same(&sent));
}

#[test]
fn a_drawing_alone_does_not_hold_back_what_others_move() {
    let (time, away) = (signal(0.0), signal(0.0));
    let draws = Rc::new(Cell::new(0));
    let drawn = Rc::clone(&draws);
    let mut app = Headless::new(80.0, 60.0, 1.0, move || {
        let bar = growing(time, 0.0, &drawn);
        column().fill().child(sliding(away)).child(bar)
    });
    animate(time, 1.0, (4.0, Curve::LINEAR));
    animate(away, 1.0, (1.0, Curve::LINEAR));
    app.play(0.5);
    let is_played = |app: &Headless| {
        let mut layers = app.scene().layers().iter();
        layers.any(|layer| layer.track().is_some())
    };
    assert!(is_played(&app), "the compositor moves the card");
    assert!(animation::needs_frames(), "the app draws the bar");
    assert!(draws.get() > 50, "{}", draws.get());
}

#[test]
fn a_drawing_alone_costs_no_frame_while_it_rests() {
    let (time, draws) = (signal(0.0), Rc::new(Cell::new(0)));
    let drawn = Rc::clone(&draws);
    let mut app = Headless::new(80.0, 60.0, 1.0, move || {
        column().fill().child(growing(time, 0.5, &drawn))
    });
    animate(time, 1.0, (1.0, Curve::LINEAR));
    app.play(FRAME);
    assert!(!animation::needs_frames());
    app.play(0.75);
    assert!(animation::needs_frames());
    app.play(1.0);
    assert_eq!((time.get(), animation::needs_frames()), (1.0, false));
}

#[test]
fn an_element_takes_what_it_was_asked_with_it() {
    let (is_shown, held) = (signal(true), Rc::new(()));
    let asked = Rc::clone(&held);
    let mut app = Headless::new(80.0, 60.0, 1.0, move || {
        let drawing = move || {
            let held = Rc::clone(&asked);
            let source = || ImageSource::Drawing(bar(9.0));
            image(source).alike_while(move || Rc::strong_count(&held) > 0)
        };
        column().child(show(is_shown, drawing))
    });
    assert_eq!(Rc::strong_count(&held), 3);
    is_shown.set(false);
    app.settle();
    assert_eq!(
        Rc::strong_count(&held),
        2,
        "only what makes another is left"
    );
}
