mod turned;

use std::cell::RefCell;
use std::rc::Rc;

use crate::{
    Anchor, Element, Headless, Node, Role, Section, Signal, column, element_ref, horizontal_scroll,
    list, list_of, measured_list, row, scroll, section_list, signal, text,
};

const WORDS: &str = "words that take one line";

fn frame(app: &Headless, label: &str) -> [f32; 4] {
    let found = app.find(label);
    found.unwrap_or_else(|| panic!("no {label:?}")).frame
}

fn numbered(index: Signal<usize>) -> Element {
    row().child(text(move || format!("Row {}", index.get())))
}

#[test]
fn rows_are_side_by_side_and_as_tall_as_the_list() {
    let app = Headless::new(300.0, 200.0, 1.0, || {
        let rows = list(1_000, 80.0, |index| {
            column()
                .accessibility_label(move || format!("Card {}", index.get()))
                .accessibility_role(Role::Button)
        });
        let rows = rows.horizontal().padding(5.0).height(90.0);
        let rows = rows.column_gap(10.0).row_gap(3.0);
        column().child(rows)
    });
    assert_eq!(frame(&app, "Card 0"), [5.0, 5.0, 80.0, 80.0]);
    assert_eq!(frame(&app, "Card 2"), [185.0, 5.0, 80.0, 80.0]);
}

#[test]
fn a_row_that_is_measured_is_as_wide_as_its_content() {
    let app = Headless::new(300.0, 200.0, 1.0, || {
        let alone = horizontal_scroll().child(text(format!("{WORDS} ")));
        let rows = measured_list(3, 10.0, |index| {
            let wide = move || index.get() == 1;
            text(move || String::from(if wide() { WORDS } else { "a" }))
        });
        column().child(alone).child(rows.horizontal().height(40.0))
    });
    let [_, _, alone, _] = frame(&app, &format!("{WORDS} "));
    let [_, _, width, height] = frame(&app, WORDS);
    assert!(width > 100.0, "more than all rows were thought to take");
    assert!((alone - width).abs() < 8.0, "{width}, and {alone} alone");
    assert_eq!(height, 40.0);
}

#[test]
fn only_the_rows_near_sight_are_built() {
    let built = Rc::new(RefCell::new(Vec::new()));
    let builds = Rc::clone(&built);
    let position = signal(0.0);
    let mut app = Headless::new(300.0, 100.0, 1.0, move || {
        let rows = list(100_000, 50.0, move |index| {
            builds.borrow_mut().push(index.get_untracked());
            numbered(index)
        });
        rows.horizontal().position(position).fill()
    });
    assert_eq!(*built.borrow(), (0..8).collect::<Vec<_>>());
    position.set(2_000_000.0);
    app.settle();
    assert_eq!(frame(&app, "Row 40000")[0], 0.0);
    assert!(built.borrow().len() < 13, "{} rows", built.borrow().len());
}

#[test]
fn a_finger_scrolls_the_list_across_and_the_page_around_it_down() {
    let (across, down) = (signal(0.0), signal(0.0));
    let mut app = Headless::new(300.0, 200.0, 1.0, move || {
        let rows = list(100, 50.0, numbered).horizontal().position(across);
        let shelf = rows.height(80.0).shrink(0.0);
        let rest = column().height(900.0).shrink(0.0);
        scroll().fill().position(down).child(shelf).child(rest)
    });
    app.drag([200.0, 40.0], [80.0, 45.0], 1.0);
    app.settle();
    assert!(across.get() > 80.0 && down.get() == 0.0);
    let before = across.get();
    app.drag([200.0, 60.0], [195.0, 10.0], 1.0);
    app.settle();
    assert!(across.get() == before && down.get() > 30.0);
}

#[test]
fn a_row_is_held_where_its_anchor_says() {
    let anchor = signal(Some(Anchor { row: 50, at: 0.5 }));
    let mut app = Headless::new(300.0, 100.0, 1.0, move || {
        let card = |index| numbered(index).width(60.0);
        let rows = measured_list(100, 20.0, card).horizontal();
        rows.anchored(anchor).fill()
    });
    assert_eq!(frame(&app, "Row 50")[0], 120.0);
    anchor.set(Some(Anchor { row: 99, at: 1.0 }));
    app.settle();
    assert_eq!(frame(&app, "Row 99")[0], 240.0);
}

#[test]
fn a_scroll_element_may_go_across_too() {
    let texts = || ["one", "two"].map(|word| text(word).shrink(0.0));
    let places = |root: Element| {
        let app = Headless::new(300.0, 100.0, 1.0, move || column().child(root));
        ["one", "two"].map(|word| frame(&app, word))
    };
    let across = places(scroll().horizontal().children(texts()));
    assert_eq!(across, places(horizontal_scroll().children(texts())));
    assert!(across[1][0] > 0.0);
}

#[test]
#[should_panic(expected = "are not sticky")]
fn headers_of_a_horizontal_list_are_not_sticky() {
    let sections = (0..3).map(|_| Section {
        header_height: 20.0,
        row_heights: vec![30.0; 5],
    });
    let sections = section_list(sections, |_| row()).sticky_headers();
    Headless::new(300.0, 100.0, 1.0, move || sections.horizontal());
}

fn stops(count: usize) -> (Headless, Signal<Vec<usize>>, Signal<f64>) {
    let (stops, position) = (signal((0..count).collect::<Vec<usize>>()), signal(0.0));
    let app = Headless::new(300.0, 100.0, 1.0, move || {
        let stop = |stop: Signal<usize>| {
            let name = text(move || format!("Stop {}", stop.get()));
            column().width(60.0).child(name)
        };
        let rows = list_of(stops, |stop| *stop, stop).horizontal();
        let rows = rows.reorderable(move |from, to| stops.move_item(from, to));
        column().child(rows.position(position).height(50.0))
    });
    (app, stops, position)
}

#[test]
fn rows_side_by_side_are_put_in_order_too() {
    let (mut app, stops, position) = stops(12);
    app.drag_held([90.0, 20.0], [200.0, 60.0], 0.4);
    assert_eq!(stops.get()[..5], [0, 2, 3, 1, 4]);
    app.settle();
    assert_eq!(frame(&app, "Stop 1")[0], 180.0);

    app.act("Stop 1", "Move left");
    app.act("Stop 0", "Move right");
    assert_eq!(stops.get()[..5], [2, 0, 1, 3, 4]);

    app.settle();
    app.press([30.0, 20.0]);
    app.advance(0.6);
    app.move_finger([290.0, 20.0], 0.3);
    app.advance(3.0);
    app.lift();
    app.settle();
    assert_eq!(position.get(), 12.0 * 60.0 - 300.0);
    assert_eq!(stops.get().last(), Some(&2));
}

#[test]
fn rows_from_right_to_left_are_put_in_order_too() {
    let (mut app, stops, position) = stops(12);
    Headless::set_right_to_left(true);
    app.settle();
    assert_eq!(frame(&app, "Stop 1")[0], 180.0);
    app.drag_held([210.0, 20.0], [100.0, 20.0], 0.4);
    assert_eq!(stops.get()[..5], [0, 2, 3, 1, 4]);
    app.settle();
    assert_eq!(frame(&app, "Stop 1")[0], 60.0);

    app.act("Stop 1", "Move right");
    app.act("Stop 0", "Move left");
    assert_eq!(stops.get()[..5], [2, 0, 1, 3, 4]);

    app.settle();
    app.press([270.0, 20.0]);
    app.advance(0.6);
    app.move_finger([10.0, 20.0], 0.3);
    app.advance(3.0);
    app.lift();
    app.settle();
    assert_eq!(position.get(), 12.0 * 60.0 - 300.0);
    assert_eq!(stops.get().last(), Some(&2));
}

#[test]
fn rows_that_run_the_other_way_than_the_app_are_put_in_order_too() {
    let stops = signal(vec![0, 1, 2, 3, 4]);
    let mut app = Headless::new(300.0, 100.0, 1.0, move || {
        let stop = |stop: Signal<usize>| {
            let name = text(move || format!("Stop {}", stop.get()));
            column().width(60.0).child(name)
        };
        let rows = list_of(stops, |stop| *stop, stop).horizontal();
        let rows = rows.reorderable(move |from, to| stops.move_item(from, to));
        column().right_to_left().child(rows.height(50.0))
    });
    assert_eq!(frame(&app, "Stop 1")[0], 180.0);
    app.drag_held([210.0, 20.0], [100.0, 20.0], 0.4);
    assert_eq!(stops.get(), [0, 2, 3, 1, 4]);
    app.settle();
    assert_eq!(frame(&app, "Stop 1")[0], 60.0);
}

#[test]
#[should_panic(expected = "goes on scrolling the way it did")]
fn a_list_described_again_does_not_turn() {
    let rows = || list(3, 20.0, |_| row());
    let shown = element_ref();
    let mut app = Headless::new(300.0, 100.0, 1.0, move || column().reference(shown));
    let (all, list) = (shown.node().expect("it is mounted"), Node::new(rows()));
    all.append(list);
    list.describe(rows().horizontal());
    app.settle();
    list.describe(rows());
}
