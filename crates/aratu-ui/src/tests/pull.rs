use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_scene::Scene;
use aratu_shell::AccessAction;

use crate::host::{access, flush, scrolling, testing};
use crate::{
    Element, Headless, PanAxis, Rgba, column, effect, fling, list, mount, row, scroll, signal, text,
};

fn flush(scene: &mut Scene) {
    flush::flush(scene, 300.0, 400.0, 1.0);
}

fn open(root: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, root, 300.0, 400.0, 1.0);
    scene
}

fn rows(count: usize) -> Element {
    let row = |_| row().height(50.0).background(Rgba::BLACK);
    list(count, 50.0, row).fill()
}

fn move_to(scene: &mut Scene, y: f32, now: f64) {
    testing::drag_move(50.0, y, now);
    flush(scene);
}

#[test]
fn a_signal_tells_how_far_a_finger_holds_the_content_past_its_start() {
    for is_elastic in [false, true] {
        let (pull, position) = (signal(9.0), signal(0.0));
        let list = rows(20).overscroll(is_elastic).position(position);
        let mut scene = open(list.pull(pull));
        assert_eq!(pull.get(), 0.0, "nothing holds it");
        testing::drag_begin(&scene, 50.0, 50.0, 0.0);
        move_to(&mut scene, 65.0, 0.02);
        move_to(&mut scene, 105.0, 0.04);
        let first = pull.get();
        assert!((20.0..40.0).contains(&first), "{first} of 40 points");
        move_to(&mut scene, 145.0, 0.06);
        let second = pull.get();
        assert!(first < second && second < 2.0 * first, "{second} of 80");
        assert_eq!(position.get(), 0.0);

        move_to(&mut scene, 60.0, 0.08);
        assert_eq!((pull.get(), position.get()), (0.0, 5.0), "the way back");
        move_to(&mut scene, 105.0, 0.1);
        assert_eq!((pull.get(), position.get()), (first, 0.0));
        testing::drag_end(1.0);
        flush(&mut scene);
        assert_eq!(pull.get(), 0.0, "the finger let go");
    }
}

#[test]
fn only_elastic_content_goes_along_with_a_pull() {
    for (is_elastic, moves) in [(false, false), (true, true)] {
        let pull = signal(0.0);
        let mut scene = open(rows(20).overscroll(is_elastic).pull(pull));
        let list = *scene.order().last().expect("the layer of the rows");
        let before = scene[list].placement();
        testing::drag_begin(&scene, 50.0, 50.0, 0.0);
        move_to(&mut scene, 65.0, 0.02);
        move_to(&mut scene, 165.0, 0.04);
        assert!(pull.get() > 0.0);
        assert_eq!(scene[list].placement() != before, moves);
        testing::drag_end(1.0);
    }
}

#[test]
fn content_that_all_fits_can_be_pulled() {
    for is_elastic in [false, true] {
        let pull = signal(0.0);
        let mut app = Headless::new(300.0, 400.0, 1.0, move || {
            let content = scroll().fill().overscroll(is_elastic);
            content.child(text("Small")).pull(pull)
        });
        let top = |app: &Headless| app.find("Small").expect("the content").frame[1];
        app.press([50.0, 50.0]);
        app.move_finger([50.0, 110.0], 0.1);
        let first = pull.get();
        app.move_finger([50.0, 170.0], 0.1);
        assert!(0.0 < first && first < pull.get(), "{first}, {}", pull.get());
        assert_eq!(top(&app) > 0.0, is_elastic);
        app.lift();
        app.settle();
        assert_eq!((pull.get(), top(&app)), (0.0, 0.0), "it was let go");
    }
}

#[test]
fn a_throw_that_reaches_the_start_is_not_a_pull() {
    let (pull, position) = (signal(0.0), signal(300.0));
    let most = Rc::new(Cell::new(0.0_f32));
    let seen = Rc::clone(&most);
    effect(move || seen.set(seen.get().max(pull.get())));
    let list = rows(20).overscroll(true).position(position);
    let mut scene = open(list.pull(pull));
    fling(position, -4_000.0);
    for _ in 0..120 {
        scrolling::advance_inertia(1.0 / 60.0, None);
        flush(&mut scene);
    }
    assert_eq!((position.get(), most.get()), (0.0, 0.0));
}

#[test]
fn content_that_is_pulled_keeps_the_drag_from_what_is_around_it() {
    for is_pulled in [false, true] {
        let pans = Rc::new(Cell::new(0));
        let (seen, pull) = (Rc::clone(&pans), signal(0.0));
        let list = if is_pulled {
            rows(20).pull(pull)
        } else {
            rows(20)
        };
        let sheet = column().fill().child(list);
        let sheet = sheet.on_pan(PanAxis::Vertical, move |_| seen.set(seen.get() + 1));
        let mut scene = open(sheet);
        testing::pointer_down(&mut scene, 50.0, 50.0, true, 0.0);
        testing::pointer_move(50.0, 65.0, 0.02);
        testing::pointer_move(50.0, 105.0, 0.04);
        testing::pointer_up(&scene, 50.0, 105.0, 0.06);
        assert_eq!(pans.get() > 0, !is_pulled);
    }
}

#[test]
fn a_screen_reader_that_goes_back_from_the_start_pulls_the_content() {
    let (pull, position) = (signal(0.0), signal(100.0));
    let told = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&told);
    effect(move || seen.borrow_mut().push(pull.get()));
    let mut scene = open(rows(20).position(position).pull(pull));
    let mut go_back = || {
        let list = access::elements()
            .into_iter()
            .find(|one| one.scroll.is_some());
        access::perform(list.expect("the list").id, AccessAction::ScrollBackward);
        flush(&mut scene);
    };
    go_back();
    assert_eq!((position.get(), told.borrow().len()), (0.0, 1), "a page");
    go_back();
    let [_, pulled, after] = told.borrow()[..] else {
        panic!("a pull and its end, not {told:?}");
    };
    assert!(pulled > 100.0 && after == 0.0, "{pulled}, then {after}");
    assert_eq!(position.get(), 0.0);
}

#[test]
fn a_screen_reader_finds_content_that_all_fits_if_it_can_be_pulled() {
    let small = || row().height(100.0).background(Rgba::BLACK);
    let found = || access::elements().iter().any(|one| one.scroll.is_some());
    let _still = open(scroll().fill().child(small()));
    assert!(!found());
    let _pulled = open(scroll().fill().child(small()).pull(signal(0.0)));
    assert!(found());
}
