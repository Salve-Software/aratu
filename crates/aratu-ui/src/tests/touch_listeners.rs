//! Elements that hear of fingers whoever has them, and that may take them.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_scene::Scene;
use aratu_shell::Pointer;

use crate::host::{flush, gestures};
use crate::{
    Element, PanAxis, PanPhase, Signal, Touch, TouchHolder, TouchPhase, column, mount, row, scroll,
    show, signal,
};

const ONE: Pointer = Pointer::Touch(0);

type Told = (&'static str, TouchPhase, [f32; 2], TouchHolder);
type Seen = Rc<RefCell<Vec<Told>>>;

struct Page {
    scene: Scene,
    seen: Seen,
    position: Signal<f64>,
    taps: Rc<Cell<u32>>,
}

fn hear(
    seen: &Seen,
    name: &'static str,
    mut takes: impl FnMut(Touch) -> bool + 'static,
) -> impl FnMut(Touch) -> bool + 'static {
    let seen = Rc::clone(seen);
    move |touch| {
        let told = (name, touch.phase, touch.at, touch.holder);
        seen.borrow_mut().push(told);
        takes(touch)
    }
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 200.0, 300.0, 1.0);
    scene
}

fn never(_: Touch) -> bool {
    false
}

impl Page {
    // A list that starts with a card, with a button in it. The card and the page around hear.
    fn new(
        page: impl FnMut(Touch) -> bool + 'static,
        card: impl FnMut(Touch) -> bool + 'static,
    ) -> Self {
        let (seen, position) = (Seen::default(), signal(0.0));
        let taps = Rc::new(Cell::new(0));
        let count = Rc::clone(&taps);
        let button = row()
            .size(180.0, 40.0)
            .on_tap(move || count.set(count.get() + 1));
        let first = column().padding(10.0).shrink(0.0).child(button);
        let rest = row().size(200.0, 900.0).shrink(0.0);
        let list = scroll().fill().position(position);
        let list = list.child(first.on_touch_within(hear(&seen, "card", card)));
        let root = column().fill().child(list.child(rest));
        Self {
            scene: open(root.on_touch_within(hear(&seen, "page", page))),
            seen,
            position,
            taps,
        }
    }

    fn down(&mut self, at: [f32; 2]) {
        gestures::finger_down(&mut self.scene, ONE, at, 0.0);
    }

    fn up(&mut self, at: [f32; 2]) {
        gestures::finger_up(&self.scene, ONE, at, 1.0);
        self.flush();
    }

    fn flush(&mut self) {
        flush::flush(&mut self.scene, 200.0, 300.0, 1.0);
    }

    fn told(&self) -> Vec<Told> {
        std::mem::take(&mut *self.seen.borrow_mut())
    }
}

#[test]
fn each_hears_from_the_innermost_out_while_the_list_scrolls() {
    let both = |phase, at, holder| [("card", phase, at, holder), ("page", phase, at, holder)];
    let mut page = Page::new(never, never);
    page.down([50.0, 45.0]);
    let nobody = TouchHolder::Nobody;
    assert_eq!(page.told(), both(TouchPhase::Began, [50.0, 45.0], nobody));
    gestures::finger_move(ONE, [50.0, 25.0], 0.01);
    assert_eq!(page.told(), both(TouchPhase::Moved, [50.0, 25.0], nobody));
    gestures::finger_move(ONE, [50.0, 5.0], 0.02);
    let other = TouchHolder::Other;
    assert_eq!(page.told(), both(TouchPhase::Moved, [50.0, 5.0], other));
    page.up([50.0, 5.0]);
    assert_eq!(page.told(), both(TouchPhase::Ended, [50.0, 5.0], other));
    assert_eq!((page.position.get(), page.taps.get()), (20.0, 0));
}

#[test]
fn a_finger_that_is_taken_scrolls_and_taps_nothing() {
    let mut page = Page::new(never, |touch| touch.phase == TouchPhase::Moved);
    page.down([50.0, 45.0]);
    page.told();
    gestures::finger_move(ONE, [50.0, 44.0], 0.01);
    gestures::finger_move(ONE, [50.0, 5.0], 0.02);
    page.up([50.0, 45.0]);
    let (own, other) = (TouchHolder::Own, TouchHolder::Other);
    let wanted = [
        ("card", TouchPhase::Moved, [50.0, 44.0], TouchHolder::Nobody),
        ("page", TouchPhase::Moved, [50.0, 44.0], other),
        ("card", TouchPhase::Moved, [50.0, 5.0], own),
        ("page", TouchPhase::Moved, [50.0, 5.0], other),
        ("card", TouchPhase::Ended, [50.0, 45.0], own),
        ("page", TouchPhase::Ended, [50.0, 45.0], other),
    ];
    assert_eq!(page.told(), wanted);
    assert_eq!((page.position.get(), page.taps.get()), (0.0, 0));
}

#[test]
fn a_tap_is_called_unless_its_end_is_taken() {
    let is_taken = Rc::new(Cell::new(false));
    let takes = Rc::clone(&is_taken);
    let at_the_end = move |touch: Touch| touch.phase == TouchPhase::Ended && takes.get();
    let mut page = Page::new(at_the_end, never);
    for (is_on, taps) in [(false, 1), (true, 1), (false, 2)] {
        is_taken.set(is_on);
        page.down([50.0, 30.0]);
        page.up([50.0, 30.0]);
        assert_eq!(page.taps.get(), taps);
    }
}

#[test]
fn a_list_that_scrolls_stops_when_its_finger_is_taken() {
    let is_taken = Rc::new(Cell::new(false));
    let takes = Rc::clone(&is_taken);
    let mut page = Page::new(move |_| takes.get(), never);
    page.down([50.0, 200.0]);
    for (at, now) in [(180.0, 0.01), (170.0, 0.02)] {
        gestures::finger_move(ONE, [50.0, at], now);
    }
    page.flush();
    assert_eq!(page.position.get(), 10.0);
    is_taken.set(true);
    for (at, now) in [(160.0, 0.03), (100.0, 0.04)] {
        gestures::finger_move(ONE, [50.0, at], now);
    }
    gestures::finger_up(&page.scene, ONE, [50.0, 100.0], 0.05);
    page.flush();
    assert_eq!(page.position.get(), 10.0);
    assert!(!crate::host::scrolling::needs_inertia_frames());
}

#[test]
fn what_had_the_finger_is_told_that_it_was_cancelled() {
    let (pans, touches) = (
        Rc::new(RefCell::new(Vec::new())),
        Rc::new(RefCell::new(Vec::new())),
    );
    let (panned, touched) = (Rc::clone(&pans), Rc::clone(&touches));
    let card = || row().size(200.0, 100.0).shrink(0.0);
    let panned = card().on_pan(PanAxis::Any, move |pan| panned.borrow_mut().push(pan.phase));
    let touched = card().on_touch(move |touch| touched.borrow_mut().push(touch.phase));
    let is_taken = Rc::new(Cell::new(false));
    let takes = Rc::clone(&is_taken);
    let root = column().fill().child(panned).child(touched);
    let mut scene = open(root.on_touch_within(move |_| takes.get()));
    for y in [50.0, 150.0] {
        is_taken.set(false);
        gestures::finger_down(&mut scene, ONE, [50.0, y], 0.0);
        gestures::finger_move(ONE, [80.0, y], 0.01);
        is_taken.set(true);
        gestures::finger_move(ONE, [90.0, y], 0.02);
        gestures::finger_up(&scene, ONE, [90.0, y], 0.03);
    }
    assert_eq!(*pans.borrow(), [PanPhase::Moved, PanPhase::Cancelled]);
    let wanted = [TouchPhase::Began, TouchPhase::Moved, TouchPhase::Cancelled];
    assert_eq!(*touches.borrow(), wanted);
}

#[test]
fn of_two_that_take_a_finger_the_innermost_has_it() {
    let mut page = Page::new(|_| true, |_| true);
    page.down([50.0, 45.0]);
    gestures::finger_move(ONE, [50.0, 5.0], 0.01);
    let told: Vec<_> = page.told().into_iter().collect();
    let holders: Vec<_> = told
        .iter()
        .map(|(name, _, _, holder)| (*name, *holder))
        .collect();
    let (nobody, own, other) = (TouchHolder::Nobody, TouchHolder::Own, TouchHolder::Other);
    let wanted = [
        ("card", nobody),
        ("page", other),
        ("card", own),
        ("page", other),
    ];
    assert_eq!(holders, wanted);
    gestures::pointer_cancel(0.02);
    let phases: Vec<_> = page
        .told()
        .iter()
        .map(|(name, phase, ..)| (*name, *phase))
        .collect();
    let cancelled = TouchPhase::Cancelled;
    assert_eq!(phases, [("card", cancelled), ("page", cancelled)]);
}

#[test]
fn one_that_leaves_hears_nothing_more() {
    let (seen, is_open) = (Seen::default(), signal(true));
    let heard = Rc::clone(&seen);
    let card = move || {
        let leave = move |touch: Touch| {
            is_open.set(touch.phase == TouchPhase::Began);
            false
        };
        row()
            .size(200.0, 50.0)
            .on_touch_within(hear(&heard, "card", leave))
    };
    let view = show(move || is_open.get(), card).fill();
    let mut scene = open(view.on_touch_within(hear(&seen, "page", never)));
    gestures::finger_down(&mut scene, ONE, [50.0, 20.0], 0.0);
    for at in [21.0, 22.0] {
        gestures::finger_move(ONE, [50.0, at], 0.01);
        flush::flush(&mut scene, 200.0, 300.0, 1.0);
    }
    let names: Vec<_> = seen.borrow().iter().map(|(name, ..)| *name).collect();
    assert_eq!(names, ["card", "page", "card", "page", "page"]);
}
