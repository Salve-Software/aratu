//! What a finger finds: the box on top, one that hears of fingers under it, or nothing.

use aratu_scene::{Rect, Scene};

use crate::host::native_views;
use crate::{
    Element, Headless, HitTest, NativeView, PanAxis, Signal, Template, column, element_ref, mount,
    native, row, scroll, show, signal, text, text_input,
};

const SIDE: f32 = 200.0;

fn over(content: Element) -> Element {
    content.absolute().inset(0.0)
}

fn painted() -> Element {
    column().fill().background(super::RED)
}

fn button(taps: Signal<u32>) -> Element {
    painted().on_tap(move || taps.update(|taps| *taps += 1))
}

fn open(root: impl FnOnce() -> Element) -> Headless {
    Headless::new(SIDE, SIDE, 1.0, root)
}

fn taps_through(veil: impl FnOnce() -> Element) -> u32 {
    let taps = signal(0);
    let mut app = open(|| column().fill().child(button(taps)).child(over(veil())));
    app.tap_at(100.0, 100.0);
    taps.get()
}

#[test]
fn a_box_keeps_the_finger_from_what_is_under_it() {
    assert_eq!(taps_through(|| column().fill()), 1, "it paints nothing");
    assert_eq!(taps_through(painted), 0);
    assert_eq!(taps_through(|| painted().hit_test(HitTest::Boxes)), 0);
}

#[test]
fn a_finger_finds_nothing_of_an_element_that_is_left_out() {
    let left_out = |content: Element| content.hit_test(HitTest::Nothing);
    assert_eq!(taps_through(|| left_out(painted())), 1);
    assert_eq!(taps_through(|| left_out(painted().child(painted()))), 1);
    let own = signal(0);
    assert_eq!(taps_through(|| left_out(painted().child(button(own)))), 1);
    assert_eq!(own.get(), 0, "nor of what hears of fingers in it");
    let asks_again = || left_out(painted().child(button(own).hit_test(HitTest::Boxes)));
    assert_eq!((taps_through(asks_again), own.get()), (1, 0));
}

#[test]
fn a_finger_goes_through_boxes_to_the_ones_that_hear_of_it() {
    let listeners = |content: Element| content.hit_test(HitTest::Listeners);
    assert_eq!(taps_through(|| listeners(painted().child(painted()))), 1);
    let own = signal(0);
    let with_a_button = || listeners(painted().child(button(own).child(painted())));
    assert_eq!((taps_through(with_a_button), own.get()), (0, 1));
    let with_a_box = || listeners(painted().child(painted().hit_test(HitTest::Boxes)));
    assert_eq!(taps_through(with_a_box), 0, "the nearest one says");
}

#[test]
fn every_kind_of_listener_is_found() {
    type Listener = fn(Element) -> Element;
    let kinds: [(&str, Listener); 8] = [
        ("a press", |it| it.on_press(|_| {})),
        ("a long press", |it| it.on_long_press(|| {})),
        ("a second tap", |it| it.on_double_tap(|_| {})),
        ("a drag", |it| it.on_pan(PanAxis::Any, |_| {})),
        ("a held drag", |it| it.on_held_pan(|_| {})),
        ("a pinch", |it| it.on_pinch(|_| {})),
        ("a touch", |it| it.on_touch(|_| {})),
        ("a touch within", |it| it.on_touch_within(|_| false)),
    ];
    for (kind, listen) in kinds {
        let veil = || column().fill().hit_test(HitTest::Listeners);
        let taps = taps_through(|| veil().child(listen(painted())));
        assert_eq!(taps, 0, "{kind}");
    }
}

#[test]
fn a_list_scrolls_by_a_drag_on_a_box_over_it() {
    for (finds, scrolls) in [
        (HitTest::Boxes, false),
        (HitTest::Listeners, true),
        (HitTest::Nothing, true),
    ] {
        let position = signal(0.0);
        let mut app = open(|| {
            let rows = (0..20).map(|_| row().height(40.0).shrink(0.0));
            let list = scroll().fill().position(position).children(rows);
            let veil = over(painted().hit_test(finds));
            column().fill().child(list).child(veil)
        });
        app.drag([100.0, 150.0], [100.0, 50.0], 0.1);
        assert_eq!(position.get() > 0.0, scrolls, "{finds:?}");
    }
}

#[test]
fn a_list_that_is_left_out_does_not_scroll() {
    let positions = [signal(0.0), signal(0.0)];
    let list = |position: Signal<f64>| {
        let rows = (0..20).map(|_| painted().height(40.0).shrink(0.0));
        scroll().fill().position(position).children(rows)
    };
    let mut app = open(|| {
        let above = over(list(positions[1]).hit_test(HitTest::Nothing));
        column().fill().child(list(positions[0])).child(above)
    });
    app.drag([100.0, 150.0], [100.0, 50.0], 0.1);
    assert!(positions[0].get() > 0.0);
    assert_eq!(positions[1].get(), 0.0);
}

#[test]
fn what_a_finger_finds_follows_a_signal() {
    let (is_passed, taps) = (signal(false), signal(0));
    let finds = move || {
        if is_passed.get() {
            HitTest::Nothing
        } else {
            HitTest::Boxes
        }
    };
    let mut app = open(|| {
        let veil = over(painted().hit_test(finds));
        column().fill().child(button(taps)).child(veil)
    });
    for (passes, expected) in [(false, 0), (true, 1), (false, 1)] {
        is_passed.set(passes);
        app.settle();
        app.tap_at(100.0, 100.0);
        assert_eq!(taps.get(), expected);
    }
}

#[test]
fn a_field_under_a_box_that_is_left_out_is_written_in() {
    let name = signal(String::new());
    let mut app = open(|| {
        let field = text_input(name).size(SIDE, 40.0);
        let veil = over(painted().hit_test(HitTest::Nothing));
        column().fill().child(field).child(veil)
    });
    app.tap_at(20.0, 20.0);
    app.type_text("Ana");
    assert_eq!(name.get(), "Ana");
}

#[test]
fn a_native_view_is_touched_through_a_box_that_is_left_out() {
    let areas = |finds: HitTest| {
        let view = native(NativeView::default()).size(SIDE, 100.0);
        let veil = column().absolute().inset(50.0).background(super::RED);
        let mut scene = Scene::new();
        let root = column().fill().child(view).child(veil.hit_test(finds));
        mount(&mut scene, root, SIDE, SIDE, 1.0);
        let found = native_views::native_view_at(&scene, 100.0, 75.0).is_some();
        let mut areas = native_views::native_view_hit_areas(&scene);
        (found, areas.pop().expect("a view").1.excluded)
    };
    let under = Rect::new(50.0, 50.0, 100.0, 50.0);
    assert_eq!(areas(HitTest::Boxes), (false, vec![under]));
    assert_eq!(areas(HitTest::Nothing), (true, vec![]));

    let view = native(NativeView::default()).hit_test(HitTest::Nothing);
    let mut scene = Scene::new();
    mount(&mut scene, view, SIDE, SIDE, 1.0);
    assert_eq!(native_views::native_view_hit_areas(&scene), []);
}

#[test]
fn copies_of_a_template_are_left_out_as_it_is() {
    let (taps, veils) = (signal(0), element_ref());
    let mut app = open(|| {
        let veils = over(column()).reference(veils);
        column().fill().child(button(taps)).child(veils)
    });
    let template = Template::new(painted().hit_test(HitTest::Nothing).child(text("veil")));
    let veils = veils.node().expect("it is mounted");
    veils.append(template.copy());
    app.settle();
    app.tap_at(100.0, 100.0);
    assert_eq!(taps.get(), 1);
}

#[test]
fn what_was_said_of_an_element_ends_with_it() {
    let (is_first, taps) = (signal(true), signal(0));
    let mut app = open(|| {
        let first = show(
            move || is_first.get(),
            || painted().hit_test(HitTest::Nothing),
        );
        let second = show(move || !is_first.get(), painted).grow(1.0);
        let veils = over(column()).child(first).child(second);
        column().fill().child(button(taps)).child(veils)
    });
    app.tap_at(100.0, 100.0);
    assert_eq!(taps.get(), 1);
    is_first.set(false);
    app.settle();
    app.tap_at(100.0, 100.0);
    assert_eq!(taps.get(), 1, "another box in the same slot");
}
