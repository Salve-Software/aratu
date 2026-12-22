use std::cell::RefCell;
use std::f32::consts::FRAC_PI_2;
use std::rc::Rc;

use aratu_scene::{Rgba, Scene};
use aratu_shell::Pointer;

use crate::host::{gestures, mounting, pinches, placing, scrolling};
use crate::{Element, PanAxis, PanPhase, Pinch, column, mount, row, scroll};

const ONE: Pointer = Pointer::Touch(0);
const TWO: Pointer = Pointer::Touch(1);
const RED: Rgba = Rgba::rgb(255, 0, 0);

/// What happened, in order.
type Log = Rc<RefCell<Vec<String>>>;

fn log(to: &Log, what: impl Into<String>) {
    to.borrow_mut().push(what.into());
}

fn taken(from: &Log) -> Vec<String> {
    std::mem::take(&mut from.borrow_mut())
}

fn button(name: &'static str, to: &Log) -> Element {
    let (pressed, tapped) = (Rc::clone(to), Rc::clone(to));
    row()
        .size(100.0, 50.0)
        .shrink(0.0)
        .background(RED)
        .on_press(move |down| {
            log(
                &pressed,
                format!("{name} {}", if down { "down" } else { "up" }),
            )
        })
        .on_tap(move || log(&tapped, format!("{name} tapped")))
}

/// A 400 by 400 view, its fingers, and a clock that goes on by a frame with each of their moves.
struct Hand {
    scene: Scene,
    now: f64,
}

impl Hand {
    fn over(root: Element) -> Self {
        mounting::reset();
        let mut scene = Scene::new();
        mount(&mut scene, root, 400.0, 400.0, 1.0);
        Self { scene, now: 0.0 }
    }

    fn settle(&mut self) {
        placing::flush(&mut self.scene, 400.0, 400.0, 1.0);
        self.now += 0.016;
    }

    fn down(&mut self, finger: Pointer, at: [f32; 2]) {
        gestures::finger_down(&mut self.scene, finger, at, self.now);
        self.settle();
    }

    fn slide(&mut self, finger: Pointer, from: [f32; 2], to: [f32; 2]) {
        for step in 1..=10 {
            let part = step as f32 / 10.0;
            let at = [0, 1].map(|axis| from[axis] + (to[axis] - from[axis]) * part);
            gestures::finger_move(finger, at, self.now);
            self.settle();
        }
    }

    fn up(&mut self, finger: Pointer, at: [f32; 2]) {
        gestures::finger_up(&self.scene, finger, at, self.now);
        self.settle();
    }
}

#[test]
fn two_fingers_press_a_button_each() {
    let said = Log::default();
    let screen = column()
        .fill()
        .child(button("a", &said))
        .child(button("b", &said));
    let mut hand = Hand::over(screen);
    hand.down(ONE, [50.0, 25.0]);
    hand.down(TWO, [50.0, 75.0]);
    hand.up(ONE, [50.0, 25.0]);
    assert_eq!(taken(&said), ["a down", "b down", "a up", "a tapped"]);
    hand.up(TWO, [50.0, 75.0]);
    assert_eq!(taken(&said), ["b up", "b tapped"]);

    hand.down(ONE, [30.0, 25.0]);
    hand.down(TWO, [70.0, 25.0]);
    hand.up(TWO, [70.0, 25.0]);
    assert_eq!(taken(&said), ["a down"], "it is the first finger's");
    hand.up(ONE, [30.0, 25.0]);
    assert_eq!(taken(&said), ["a up", "a tapped"]);
}

#[test]
fn a_finger_scrolls_while_another_taps() {
    let said = Log::default();
    let position = crate::signal(0.0);
    let rows = (0..40).map(|_| row().height(50.0).shrink(0.0).background(RED));
    let list = rows.fold(scroll().position(position).height(300.0), Element::child);
    let screen = column().fill().child(list).child(button("a", &said));
    let mut hand = Hand::over(screen);
    hand.down(ONE, [50.0, 250.0]);
    hand.slide(ONE, [50.0, 250.0], [50.0, 150.0]);
    let scrolled = position.get();
    assert!(scrolled > 80.0, "{scrolled}");

    hand.down(TWO, [50.0, 325.0]);
    hand.up(TWO, [50.0, 325.0]);
    assert_eq!(taken(&said), ["a down", "a up", "a tapped"]);

    hand.down(TWO, [300.0, 250.0]);
    hand.slide(TWO, [300.0, 250.0], [300.0, 100.0]);
    assert_eq!(position.get(), scrolled, "the list is the first finger's");
    hand.slide(ONE, [50.0, 150.0], [50.0, 100.0]);
    assert!(position.get() > scrolled + 40.0);
}

/// An element of 200 by 100 that tells of its pinches, at the top left unless something is around it.
fn picture(pinches: &Rc<RefCell<Vec<Pinch>>>) -> Element {
    let pinches = Rc::clone(pinches);
    row()
        .size(200.0, 100.0)
        .shrink(0.0)
        .background(RED)
        .on_pinch(move |pinch| pinches.borrow_mut().push(pinch))
}

#[test]
fn an_element_that_shows_nothing_hears_two_taps_and_two_fingers() {
    let said = Log::default();
    let (tapped, pinched) = (Rc::clone(&said), Rc::clone(&said));
    let bare = || row().size(200.0, 100.0).shrink(0.0);
    let screen = column()
        .fill()
        .child(bare().on_double_tap(move |_| log(&tapped, "tapped twice")))
        .child(bare().on_pinch(move |_| log(&pinched, "pinched")));
    let mut hand = Hand::over(screen);
    for _ in 0..2 {
        hand.down(ONE, [50.0, 50.0]);
        hand.up(ONE, [50.0, 50.0]);
    }
    assert_eq!(taken(&said), ["tapped twice"]);

    hand.down(ONE, [40.0, 140.0]);
    hand.down(TWO, [90.0, 140.0]);
    hand.slide(TWO, [90.0, 140.0], [140.0, 140.0]);
    let heard = taken(&said);
    assert!(!heard.is_empty() && heard.iter().all(|what| what == "pinched"));
}

#[test]
fn two_fingers_move_enlarge_and_turn_an_element() {
    let pinches = Rc::default();
    let said = Log::default();
    let screen = picture(&pinches).child(button("a", &said));
    let mut hand = Hand::over(column().fill().child(screen));
    hand.down(ONE, [40.0, 40.0]);
    hand.down(TWO, [90.0, 40.0]);
    hand.slide(TWO, [90.0, 40.0], [140.0, 40.0]);
    assert_eq!(
        taken(&said),
        ["a down", "a up"],
        "let go of as they take the picture"
    );

    let last = *pinches.borrow().last().expect("a pinch");
    assert_eq!(last.phase, PanPhase::Moved);
    let apart = 100.0 / 60.0;
    assert!((last.scale - apart).abs() < 1e-3, "from past the slop on");
    assert_eq!(last.size, [200.0, 100.0]);
    assert!(last.turn.abs() < 1e-6);
    assert!((last.about[0] - (70.0 - 100.0)).abs() < 1.0 && last.about[1] == -10.0);

    pinches.borrow_mut().clear();
    hand.slide(ONE, [40.0, 40.0], [60.0, 60.0]);
    hand.slide(TWO, [140.0, 40.0], [160.0, 60.0]);
    let moved = *pinches.borrow().last().expect("a pinch");
    assert!((moved.scale - last.scale).abs() < 1e-3, "both went as far");
    let went = [moved.by[0] - last.by[0], moved.by[1] - last.by[1]];
    assert!((went[0] - 20.0).abs() < 1e-3 && (went[1] - 20.0).abs() < 1e-3);

    hand.slide(TWO, [160.0, 60.0], [160.0, 160.0]);
    hand.slide(TWO, [160.0, 160.0], [60.0, 160.0]);
    let turned = *pinches.borrow().last().expect("a pinch");
    assert!(
        (turned.turn - FRAC_PI_2).abs() < 1e-3,
        "a quarter clockwise"
    );

    hand.up(TWO, [60.0, 160.0]);
    let over = *pinches.borrow().last().expect("a pinch");
    assert_eq!(over.phase, PanPhase::Released);
    let told = pinches.borrow().len();
    hand.up(ONE, [60.0, 60.0]);
    assert_eq!(pinches.borrow().len(), told);
    assert!(taken(&said).is_empty(), "and nothing is tapped");
}

#[test]
fn a_pinch_is_about_the_element_where_it_is_shown() {
    let pinches = Rc::default();
    let rows = (0..4).map(|_| row().height(50.0).shrink(0.0));
    let list = rows.fold(scroll().fill(), Element::child);
    let list = list
        .position(crate::signal(150.0))
        .child(picture(&pinches))
        .child(row().height(900.0).shrink(0.0));
    let screen = column().size(200.0, 200.0).scale(2.0).child(list);
    let mut hand = Hand::over(column().fill().padding(100.0).child(screen));
    hand.down(ONE, [180.0, 200.0]);
    hand.down(TWO, [220.0, 200.0]);
    hand.slide(TWO, [220.0, 200.0], [260.0, 200.0]);
    let last = *pinches.borrow().last().expect("a pinch");
    let near = |value: f32, to: f32| (value - to).abs() < 1e-3;
    assert!(near(last.about[0], 3.0) && near(last.about[1], 0.0));
    assert!(near(last.by[0], 7.0), "half, as it is twice as large");
}

#[test]
fn a_list_keeps_a_finger_that_scrolls_it_and_a_pinch_its_two() {
    let pinches = Rc::default();
    let position = crate::signal(0.0);
    let rows = (0..40).map(|_| row().height(50.0).shrink(0.0));
    let list = scroll()
        .position(position)
        .height(300.0)
        .child(picture(&pinches));
    let mut hand = Hand::over(rows.fold(list, Element::child));
    hand.down(ONE, [50.0, 90.0]);
    hand.slide(ONE, [50.0, 90.0], [50.0, 60.0]);
    hand.down(TWO, [120.0, 50.0]);
    hand.slide(TWO, [120.0, 50.0], [180.0, 50.0]);
    assert!(pinches.borrow().is_empty(), "the first one scrolls");
    hand.up(ONE, [50.0, 60.0]);
    hand.up(TWO, [180.0, 50.0]);
    scrolling::coast_at(5.0, 5.0);
    hand.settle();

    position.set(0.0);
    hand.settle();
    hand.down(ONE, [50.0, 50.0]);
    hand.down(TWO, [90.0, 50.0]);
    hand.slide(TWO, [90.0, 50.0], [180.0, 50.0]);
    hand.slide(ONE, [50.0, 50.0], [50.0, 10.0]);
    assert!(pinches.borrow().last().expect("a pinch").scale > 1.5);
    assert_eq!(position.get(), 0.0, "the list stays");
}

#[test]
fn the_finger_that_is_left_goes_on_by_itself() {
    let (pinches, pans) = (Rc::default(), Rc::new(RefCell::new(Vec::new())));
    let panned = Rc::clone(&pans);
    let picture = picture(&pinches).on_pan(PanAxis::Any, move |pan| panned.borrow_mut().push(pan));
    let mut hand = Hand::over(column().fill().child(picture));
    hand.down(ONE, [50.0, 50.0]);
    hand.slide(ONE, [50.0, 50.0], [70.0, 50.0]);
    hand.down(TWO, [120.0, 50.0]);
    hand.slide(TWO, [120.0, 50.0], [160.0, 50.0]);
    let last = *pans.borrow().last().expect("a pan");
    assert_eq!((last.phase, last.speed), (PanPhase::Released, [0.0, 0.0]));
    assert!(
        !pinches.borrow().is_empty(),
        "it was only the picture's own"
    );

    pans.borrow_mut().clear();
    hand.up(TWO, [160.0, 50.0]);
    hand.slide(ONE, [70.0, 50.0], [70.0, 90.0]);
    let last = *pans.borrow().last().expect("a pan");
    assert_eq!(last.phase, PanPhase::Moved);
    assert!(last.by[1] > 20.0, "{last:?}");

    hand.down(TWO, [120.0, 90.0]);
    hand.slide(TWO, [120.0, 90.0], [190.0, 90.0]);
    gestures::pointer_cancel();
    let over = *pinches.borrow().last().expect("a pinch");
    assert_eq!((over.phase, over.speed), (PanPhase::Cancelled, [0.0, 0.0]));
}

#[test]
fn a_trackpad_enlarges_and_turns_what_is_under_the_cursor() {
    let (pinches, tapped) = (Rc::default(), Log::default());
    let screen = column().child(picture(&pinches).child(button("send", &tapped)));
    let mut hand = Hand::over(screen);
    for _ in 0..3 {
        pinches::spread(&hand.scene, [50.0, 25.0], 1.1, 0.0, hand.now);
        pinches::spread(&hand.scene, [50.0, 25.0], 1.0, 0.1, hand.now);
        hand.settle();
    }
    pinches::spread_ended(hand.now);
    let told = std::mem::take(&mut *pinches.borrow_mut());
    let phases: Vec<_> = told.iter().map(|pinch| pinch.phase).collect();
    assert_eq!(phases[..6], [PanPhase::Moved; 6]);
    assert_eq!(phases[6..], [PanPhase::Released]);
    let last = told[6];
    assert!(
        (last.scale - 1.1_f32.powi(3)).abs() < 1e-3,
        "{}",
        last.scale
    );
    assert!((last.turn - 0.3).abs() < 1e-3, "{}", last.turn);
    assert!(last.by.iter().all(|by| by.abs() < 1e-3));
    assert!(taken(&tapped).is_empty(), "nothing is pressed");

    pinches::spread(&hand.scene, [350.0, 390.0], 2.0, 0.0, hand.now);
    assert!(pinches.borrow().is_empty(), "nothing there takes it");
}
