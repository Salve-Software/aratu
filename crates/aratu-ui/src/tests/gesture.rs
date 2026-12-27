use crate::host::testing;
use crate::host::wishes::wishes;
use std::cell::RefCell;
use std::rc::Rc;

use aratu_scene::Scene;
use aratu_shell::Pointer;

use crate::host::{flush, gestures};
use crate::{
    Element, Headless, Pan, PanAxis, PanPhase, Rgba, Signal, column, mount, row, scroll, signal,
};

const RED: Rgba = Rgba::rgb(255, 0, 0);

type Seen<T> = Rc<RefCell<Vec<T>>>;

fn recorder<T: 'static>() -> (Seen<T>, impl FnMut(T) + 'static) {
    let seen = Rc::new(RefCell::new(Vec::new()));
    let sink = seen.clone();
    (seen, move |event| sink.borrow_mut().push(event))
}

fn moves(seen: &Seen<Pan>) -> Vec<(PanPhase, [f32; 2])> {
    seen.borrow()
        .iter()
        .map(|pan| (pan.phase, pan.by))
        .collect()
}

fn screen(content: Element) -> Scene {
    let mut scene = Scene::new();
    mount(&mut scene, content, 200.0, 200.0, 1.0);
    scene
}

fn card(axis: PanAxis) -> (Seen<Pan>, Element) {
    let (seen, on_pan) = recorder();
    let card = row().size(200.0, 60.0).background(RED).on_pan(axis, on_pan);
    (seen, card)
}

fn tall(first: Element) -> Element {
    let rows = (0..20).map(|_| row().size(200.0, 40.0).background(RED));
    scroll().fill().child(first).children(rows)
}

#[test]
fn a_pan_tells_where_the_finger_is_on_the_element() {
    let (seen, card) = card(PanAxis::Vertical);
    let position = signal(30.0);
    let page = scroll().fill().position(position);
    let above = row().size(200.0, 70.0).shrink(0.0);
    let below = row().size(200.0, 400.0).shrink(0.0);
    let card = card.shrink(0.0).offset(|| [15.0, 5.0]);
    let mut scene = screen(page.child(above).child(card).child(below));

    testing::pointer_down(&mut scene, 60.0, 50.0, true, 0.0);
    testing::pointer_move(61.0, 65.0, 0.02);
    testing::pointer_move(58.0, 95.0, 0.04);
    testing::pointer_up(&scene, 58.0, 95.0, 0.05);
    let places = |pan: &Pan| (pan.from, pan.at);
    let found: Vec<_> = seen.borrow().iter().map(places).collect();
    let end = ([45.0, 5.0], [43.0, 50.0]);
    assert_eq!(found, [([45.0, 5.0], [46.0, 20.0]), end, end]);
}

#[test]
fn a_pan_reports_its_travel_from_where_it_was_recognized() {
    let (seen, card) = card(PanAxis::Any);
    let mut scene = screen(column().fill().child(card));

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 0.0);
    testing::pointer_move(56.0, 30.0, 0.01);
    assert!(seen.borrow().is_empty(), "still within the slop");
    testing::pointer_move(65.0, 30.0, 0.02);
    testing::pointer_move(85.0, 34.0, 0.04);
    testing::pointer_up(&scene, 85.0, 34.0, 0.05);

    let expected = [
        (PanPhase::Moved, [0.0, 0.0]),
        (PanPhase::Moved, [20.0, 4.0]),
        (PanPhase::Released, [20.0, 4.0]),
    ];
    assert_eq!(moves(&seen), expected);
    let steps: Vec<_> = seen.borrow().iter().map(|pan| pan.step).collect();
    assert_eq!(steps, [[0.0, 0.0], [20.0, 4.0], [0.0, 0.0]]);
    let Pan { speed, size, .. } = seen.borrow()[2];
    assert_eq!(size, [200.0, 60.0]);
    assert!(
        (speed[0] - 875.0).abs() < 1.0,
        "35 points in 0.04 s: {speed:?}"
    );
}

#[test]
fn a_mouse_pans_and_a_click_still_taps() {
    let (seen, card) = card(PanAxis::Any);
    let taps = signal(0);
    let card = card.on_tap(move || taps.update(|taps| *taps += 1));
    let mut scene = screen(column().fill().child(card));

    testing::pointer_down(&mut scene, 50.0, 30.0, false, 0.0);
    testing::pointer_up(&scene, 53.0, 30.0, 0.1);
    assert_eq!((taps.get(), seen.borrow().len()), (1, 0));

    testing::pointer_down(&mut scene, 50.0, 30.0, false, 0.2);
    testing::pointer_move(80.0, 30.0, 0.3);
    testing::pointer_up(&scene, 80.0, 30.0, 0.4);
    assert_eq!(taps.get(), 1, "a pan does not tap");
    assert_eq!(seen.borrow().len(), 2);
}

#[test]
fn a_pan_that_starts_one_way_leaves_the_others_to_what_is_around() {
    let ways = [
        (PanAxis::Left, [-20.0, 4.0]),
        (PanAxis::Right, [20.0, 4.0]),
        (PanAxis::Up, [4.0, -20.0]),
        (PanAxis::Down, [4.0, 20.0]),
    ];
    for (allowed, _) in ways {
        for (axis, [across, down]) in ways {
            let ((inner, card), (outer, on_outer)) = (card(allowed), recorder());
            let page = column().fill().on_pan(PanAxis::Any, on_outer).child(card);
            let mut scene = screen(page);
            testing::pointer_down(&mut scene, 50.0, 30.0, true, 0.0);
            testing::pointer_move(50.0 + across, 30.0 + down, 0.02);
            testing::pointer_move(50.0, 30.0, 0.04);
            let seen = [inner.borrow().len(), outer.borrow().len()];
            let expected = if axis == allowed { [2, 0] } else { [0, 2] };
            assert_eq!(seen, expected, "{axis:?} where {allowed:?} is taken");
            testing::pointer_up(&scene, 50.0, 30.0, 0.05);
        }
    }
}

#[test]
fn a_sideways_pan_and_a_scroll_share_a_finger_by_direction() {
    let (seen, card) = card(PanAxis::Horizontal);
    let mut scene = screen(tall(card));

    testing::pointer_down(&mut scene, 50.0, 50.0, true, 0.0);
    testing::pointer_move(52.0, 30.0, 0.01);
    testing::pointer_move(90.0, 20.0, 0.02);
    testing::pointer_up(&scene, 90.0, 20.0, 0.5);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    let scrolled = scene.layers()[1].offset();
    assert_eq!(scrolled, [0.0, -10.0], "it went up first");
    assert!(seen.borrow().is_empty());

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 1.0);
    testing::pointer_move(70.0, 28.0, 1.01);
    testing::pointer_move(90.0, 0.0, 1.02);
    testing::pointer_up(&scene, 90.0, 0.0, 1.03);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert_eq!(
        scene.layers()[1].offset(),
        scrolled,
        "the pan keeps the finger"
    );
    assert_eq!(moves(&seen)[1], (PanPhase::Moved, [20.0, -28.0]));
}

#[test]
fn a_scroll_at_its_top_gives_the_finger_to_the_sheet_around_it() {
    let (seen, on_pan) = recorder();
    let sheet = column()
        .fill()
        .on_pan(PanAxis::Vertical, on_pan)
        .child(tall(row().size(200.0, 40.0).background(RED)));
    let mut scene = screen(sheet);

    testing::pointer_down(&mut scene, 50.0, 50.0, true, 0.0);
    testing::pointer_move(50.0, 80.0, 0.01);
    testing::pointer_move(50.0, 95.0, 0.02);
    testing::pointer_up(&scene, 50.0, 95.0, 0.5);
    assert_eq!(
        moves(&seen)[1],
        (PanPhase::Moved, [0.0, 15.0]),
        "pulled down"
    );

    seen.borrow_mut().clear();
    testing::pointer_down(&mut scene, 50.0, 95.0, true, 1.0);
    testing::pointer_move(50.0, 60.0, 1.01);
    testing::pointer_move(50.0, 40.0, 1.02);
    testing::pointer_up(&scene, 50.0, 40.0, 1.5);
    assert!(seen.borrow().is_empty(), "pushed up, the content scrolls");
}

#[test]
fn a_pan_inside_another_takes_the_finger_first() {
    let (outer, on_outer) = recorder::<Pan>();
    let (inner, card) = card(PanAxis::Horizontal);
    let page = column().fill().on_pan(PanAxis::Any, on_outer).child(card);
    let mut scene = screen(page);

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 0.0);
    testing::pointer_move(80.0, 30.0, 0.01);
    testing::pointer_up(&scene, 80.0, 30.0, 0.02);
    assert_eq!((inner.borrow().len(), outer.borrow().len()), (2, 0));

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 1.0);
    testing::pointer_move(50.0, 60.0, 1.01);
    testing::pointer_up(&scene, 50.0, 60.0, 1.02);
    assert_eq!((inner.borrow().len(), outer.borrow().len()), (2, 2));
}

#[test]
fn a_pan_measures_in_the_space_the_element_sits_in() {
    let (seen, card) = card(PanAxis::Any);
    let zoomed = column().size(200.0, 200.0).scale(0.5).child(card);
    let mut scene = screen(zoomed);

    testing::pointer_down(&mut scene, 100.0, 60.0, true, 0.0);
    testing::pointer_move(112.0, 60.0, 0.01);
    testing::pointer_move(122.0, 60.0, 0.02);
    testing::pointer_up(&scene, 122.0, 60.0, 0.03);

    let [x, y] = seen.borrow()[1].by;
    assert!((x - 20.0).abs() < 0.01 && y.abs() < 0.01, "{x}, {y}");
}

#[test]
fn a_cancelled_pointer_neither_taps_nor_throws() {
    let (presses, on_press) = recorder();
    let (seen, card) = card(PanAxis::Any);
    let taps = signal(0);
    let card = card
        .on_press(on_press)
        .on_tap(move || taps.update(|taps| *taps += 1));
    let mut scene = screen(column().fill().child(card));

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 0.0);
    gestures::pointer_cancel(0.05);
    assert_eq!(
        (taps.get(), presses.borrow().as_slice()),
        (0, &[true, false][..])
    );

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 1.0);
    testing::pointer_move(80.0, 30.0, 1.01);
    testing::pointer_move(90.0, 30.0, 1.02);
    gestures::pointer_cancel(1.03);
    testing::pointer_up(&scene, 90.0, 30.0, 1.03);
    assert_eq!(
        moves(&seen).last(),
        Some(&(PanPhase::Cancelled, [10.0, 0.0]))
    );
    assert_eq!(taps.get(), 0);
}

#[test]
fn a_still_pointer_becomes_a_long_press_and_then_no_tap() {
    let (holds, mut on_hold) = recorder();
    let (presses, on_press) = recorder();
    let taps = signal(0);
    let card = row()
        .size(200.0, 60.0)
        .on_press(on_press)
        .on_long_press(move || on_hold(()))
        .on_tap(move || taps.update(|taps| *taps += 1));
    let mut scene = screen(column().fill().child(card));

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 1.0);
    testing::pointer_move(54.0, 33.0, 1.2);
    assert_eq!(wishes().long_press, Some(1.5));
    gestures::fire_long_presses(1.4);
    assert_eq!(holds.borrow().len(), 0);
    gestures::fire_long_presses(1.5);
    gestures::fire_long_presses(1.6);
    assert_eq!(holds.borrow().len(), 1);
    assert_eq!(*presses.borrow(), [true, false]);
    testing::pointer_up(&scene, 54.0, 33.0, 1.7);
    assert_eq!(taps.get(), 0);
    assert_eq!(wishes().long_press, None);
}

#[test]
fn a_long_press_tells_where_the_finger_went_down() {
    let place = signal(None);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let card = row().size(200.0, 60.0);
        let card = card.on_long_press_at(move |at| place.set(Some(at)));
        column().fill().padding(20.0).child(card)
    });
    app.press([40.0, 70.0]);
    app.advance(0.6);
    let held = place.get().expect("a long press");
    assert_eq!((held.about, held.size), ([-80.0, 20.0], [200.0, 60.0]));
}

fn holds_and_taps() -> (Seen<()>, Signal<i32>, Scene) {
    let (holds, mut on_hold) = recorder();
    let taps = signal(0);
    let card = row().size(200.0, 60.0).on_long_press(move || on_hold(()));
    let card = card.on_tap(move || taps.update(|taps| *taps += 1));
    (holds, taps, screen(column().fill().child(card)))
}

#[test]
fn a_touch_that_the_app_hears_of_late_is_held_from_then_on() {
    let (holds, taps, mut scene) = holds_and_taps();
    testing::pointer_down(&mut scene, 50.0, 30.0, true, 1.0);
    gestures::count_hold_from(Pointer::Touch(0), 1.6);
    assert_eq!(wishes().long_press, Some(2.1));
    gestures::fire_long_presses(1.61);
    testing::pointer_up(&scene, 50.0, 30.0, 1.07);
    assert_eq!((holds.borrow().len(), taps.get()), (0, 1));
}

#[test]
fn a_long_press_that_is_due_while_the_app_is_busy_waits_for_the_lift_once() {
    let (holds, taps, mut scene) = holds_and_taps();
    testing::pointer_down(&mut scene, 50.0, 30.0, true, 1.0);
    assert!(!gestures::fire_long_presses(1.9), "it may have lifted");
    testing::pointer_up(&scene, 50.0, 30.0, 1.1);
    assert_eq!((holds.borrow().len(), taps.get()), (0, 1));

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 3.0);
    assert!(!gestures::fire_long_presses(3.9));
    let due = wishes().long_press.expect("the finger is there");
    assert!((3.9..4.0).contains(&due), "{due}");
    assert!(gestures::fire_long_presses(due + 0.2));
    assert_eq!(holds.borrow().len(), 1);
}

#[test]
fn a_pointer_that_moves_or_lifts_is_no_long_press() {
    let (holds, mut on_hold) = recorder();
    let card = row().size(200.0, 60.0).on_long_press(move || on_hold(()));
    let mut scene = screen(column().fill().child(card));

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 0.0);
    testing::pointer_move(70.0, 30.0, 0.1);
    gestures::fire_long_presses(1.0);
    testing::pointer_up(&scene, 70.0, 30.0, 1.1);
    testing::pointer_down(&mut scene, 50.0, 30.0, true, 2.0);
    testing::pointer_up(&scene, 50.0, 30.0, 2.1);
    gestures::fire_long_presses(3.0);

    assert!(holds.borrow().is_empty());
}

#[test]
fn a_panned_element_that_leaves_lets_go_of_the_finger() {
    let shown = signal(true);
    let (seen, on_pan) = recorder();
    let on_pan = Rc::new(RefCell::new(on_pan));
    let page = column().fill().child(crate::show(
        move || shown.get(),
        move || {
            let on_pan = Rc::clone(&on_pan);
            row()
                .size(200.0, 60.0)
                .on_pan(PanAxis::Any, move |pan| (on_pan.borrow_mut())(pan))
        },
    ));
    let mut scene = screen(page);

    testing::pointer_down(&mut scene, 50.0, 30.0, true, 0.0);
    testing::pointer_move(80.0, 30.0, 0.01);
    shown.set(false);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    testing::pointer_move(90.0, 30.0, 0.02);
    testing::pointer_up(&scene, 90.0, 30.0, 0.03);

    assert_eq!(moves(&seen), [(PanPhase::Moved, [0.0, 0.0])]);
}

fn held_card() -> (Seen<Pan>, Element) {
    let (seen, on_pan) = recorder();
    let card = row().size(200.0, 60.0).background(RED);
    (seen, card.on_held_pan(on_pan))
}

#[test]
fn a_finger_that_was_held_drags_and_scrolls_nothing() {
    let (seen, card) = held_card();
    let taps = signal(0);
    let card = card.on_tap(move || taps.update(|taps| *taps += 1));
    let mut scene = screen(tall(card));
    testing::pointer_down(&mut scene, 50.0, 30.0, true, 0.0);
    testing::pointer_move(53.0, 30.0, 0.1);
    assert!(!gestures::fire_long_presses(0.4));
    assert!(gestures::fire_long_presses(0.51));
    testing::pointer_move(53.0, 34.0, 0.6);
    testing::pointer_move(60.0, 90.0, 0.7);
    testing::pointer_up(&scene, 60.0, 90.0, 0.8);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    let expected = [
        (PanPhase::Moved, [0.0, 0.0]),
        (PanPhase::Moved, [0.0, 4.0]),
        (PanPhase::Moved, [7.0, 60.0]),
        (PanPhase::Released, [7.0, 60.0]),
    ];
    assert_eq!(moves(&seen), expected);
    assert_eq!(scene.layers()[1].offset(), [0.0, 0.0]);
    assert_eq!(taps.get(), 0);
}

#[test]
fn a_finger_that_moves_before_scrolls() {
    let (seen, card) = held_card();
    let mut scene = screen(tall(card));
    testing::pointer_down(&mut scene, 50.0, 50.0, true, 0.0);
    testing::pointer_move(50.0, 30.0, 0.1);
    testing::pointer_move(50.0, 10.0, 0.2);
    assert!(!gestures::fire_long_presses(1.0));
    testing::pointer_up(&scene, 50.0, 10.0, 1.1);
    flush::flush(&mut scene, 200.0, 200.0, 1.0);
    assert!(seen.borrow().is_empty());
    assert_eq!(scene.layers()[1].offset(), [0.0, -20.0]);
}

#[test]
fn a_mouse_drags_at_once_what_a_finger_has_to_hold() {
    let (seen, card) = held_card();
    let mut scene = screen(tall(card));
    testing::pointer_down(&mut scene, 50.0, 30.0, false, 0.0);
    testing::pointer_move(50.0, 42.0, 0.1);
    testing::pointer_move(50.0, 52.0, 0.2);
    testing::pointer_up(&scene, 50.0, 52.0, 0.3);
    let phases: Vec<_> = moves(&seen).into_iter().map(|(phase, _)| phase).collect();
    let expected = [PanPhase::Moved, PanPhase::Moved, PanPhase::Released];
    assert_eq!(phases, expected);
}
