//! A node leaves what goes by itself, as a row does, and waits as it is to be put again.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::super::{BLUE, RED, in_window, quad_at};
use super::{card, screen};
use crate::host::memory::nodes_in_use;
use crate::host::text_input;
use crate::{
    Element, Headless, Node, Transition, column, list, on_cleanup, overlay, row, scroll, show,
    signal, text,
};

fn counter(name: &str) -> Node {
    let name = name.to_string();
    Node::build(move || {
        let taps = signal(0);
        row()
            .child(text(move || format!("{name} {}", taps.get())))
            .on_tap(move || taps.update(|taps| *taps += 1))
    })
}

fn height(node: Node) -> Option<f32> {
    node.frame().map(|frame| frame.h)
}

#[test]
fn a_node_outlives_the_row_the_item_and_the_view_that_have_it() {
    let (mut app, all) = screen();
    let [first, second, item, shown] = ["first", "second", "item", "shown"].map(counter);
    let (count, items, is_shown) = (signal(2_usize), signal(vec![1]), signal(true));
    let rows = list(
        move || count.get(),
        20.0,
        move |index| row().node([first, second][index.get_untracked()]),
    );
    all.append(Node::new(rows.height(60.0)));
    let each = column().each_value(move || items.get(), move |_| row().node(item));
    all.append(Node::new(each));
    all.append(Node::new(show(
        move || is_shown.get(),
        move || row().node(shown),
    )));
    app.settle();
    assert_eq!(app.read(), ["first 0", "second 0", "item 0", "shown 0"]);
    for name in ["second", "item", "shown"] {
        app.tap(name);
    }
    count.set(1);
    items.set(Vec::new());
    is_shown.set(false);
    app.settle();
    assert_eq!(app.read(), ["first 0"]);
    for cell in [second, item, shown] {
        assert!(cell.is_alive());
        assert_eq!(cell.frame(), None);
        all.append(cell);
        assert!(cell.frame().is_some());
    }
    app.settle();
    assert_eq!(app.read(), ["first 0", "second 1", "item 1", "shown 1"]);
    app.tap("item");
    app.settle();
    assert_eq!(app.read()[2], "item 2");
}

#[test]
fn it_is_shown_again_as_it_was() {
    let is_open = signal(true);
    let page = Node::new(scroll().height(100.0));
    let lines: Vec<_> = (0..20).map(|_| card(20.0)).collect();
    for line in &lines {
        page.append(*line);
    }
    let mut app = Headless::new(400.0, 400.0, 1.0, move || {
        let content = move || column().node(page);
        column().fill().child(show(move || is_open.get(), content))
    });
    app.drag([50.0, 90.0], [50.0, 40.0], 0.5);
    app.settle();
    let scrolled = lines[0].frame();
    assert!(scrolled.is_some_and(|frame| frame.y < -30.0));
    for is_shown in [false, true] {
        is_open.set(is_shown);
        app.settle();
        let frame = lines[0].frame();
        assert_eq!(frame, scrolled.filter(|_| is_shown));
        let hit = app.scene().hit_test(50.0, 50.0);
        assert_eq!(hit.is_some(), is_shown);
    }
}

fn red_boxes(app: &Headless) -> Vec<[f32; 2]> {
    let layers = app.scene().layers().iter();
    let boxes = layers.flat_map(|layer| {
        let quads = layer.quads.rects().iter().zip(layer.quads.styles());
        let red = quads.filter(|(_, style)| style.fill == RED);
        red.map(|(rect, _)| in_window(layer, *rect))
    });
    boxes.map(|shown| [shown.x, shown.y]).collect()
}

#[test]
fn what_first_moves_while_it_waits_shows_where_it_is_then() {
    let holders: [fn(Node) -> Element; 3] = [
        |mark| {
            row()
                .size(80.0, 80.0)
                .background(BLUE)
                .mask(row().node(mark))
        },
        |mark| scroll().child(row().offset([5.0, 0.0]).node(mark)),
        |mark| row().node(mark),
    ];
    for (holder, left) in holders.into_iter().zip([30.0, 35.0, 30.0]) {
        let (is_open, mark) = (signal(true), card(20.0));
        let page = Node::new(column().padding(30.0).child(holder(mark)));
        let mut app = Headless::new(400.0, 400.0, 1.0, move || {
            let content = move || column().node(page);
            column().fill().child(show(move || is_open.get(), content))
        });
        assert_eq!(red_boxes(&app), [[left, 30.0]]);
        is_open.set(false);
        app.settle();
        mark.set_offset([0.0, 7.0]);
        app.settle();
        is_open.set(true);
        app.settle();
        assert_eq!(red_boxes(&app), [[left, 37.0]]);
    }
}

#[test]
fn what_waits_hears_nothing_and_shows_nothing_over_the_app() {
    let (is_open, words) = (signal(true), signal(String::new()));
    let cover = || column().absolute().inset(0.0).background(BLUE);
    let page = column()
        .child(crate::text_input(words).size(100.0, 20.0))
        .child(overlay(|| true, move || cover().height(40.0).top(200.0)));
    let page = Node::new(page.background(RED));
    let mut app = Headless::new(400.0, 400.0, 1.0, move || {
        let content = move || column().node(page);
        column().fill().child(show(move || is_open.get(), content))
    });
    app.tap_at(50.0, 10.0);
    app.type_text("one");
    assert_eq!(words.get(), "one");
    is_open.set(false);
    app.settle();
    text_input::type_text(" two");
    app.advance(0.01);
    assert_eq!(words.get(), "one");
    let hits = [10.0, 210.0].map(|y| app.scene().hit_test(50.0, y).is_some());
    assert_eq!(hits, [false; 2]);
    assert!(app.elements().is_empty());
    is_open.set(true);
    app.settle();
    assert_eq!(quad_at(app.scene(), 390.0, 10.0).1.fill, RED);
    assert_eq!(quad_at(app.scene(), 390.0, 210.0).1.fill, BLUE);
    page.remove();
    app.settle();
    assert!(app.scene().hit_test(50.0, 210.0).is_none());
}

#[test]
fn a_finger_that_is_down_on_it_does_nothing_more() {
    let (is_open, heard) = (signal(true), Rc::new(Cell::new(0)));
    let hear = || {
        let heard = Rc::clone(&heard);
        move || heard.set(heard.get() + 1)
    };
    let cell = Node::new(row().height(40.0).on_tap(hear()).on_long_press(hear()));
    let mut app = Headless::new(400.0, 400.0, 1.0, move || {
        let content = move || column().node(cell);
        column().fill().child(show(move || is_open.get(), content))
    });
    app.press([50.0, 10.0]);
    is_open.set(false);
    app.advance(1.0);
    app.lift();
    app.settle();
    assert_eq!(heard.get(), 0);
    is_open.set(true);
    app.settle();
    app.tap_at(50.0, 10.0);
    assert_eq!(heard.get(), 1);
}

#[test]
fn it_goes_from_one_view_to_another() {
    let (mut app, all) = screen();
    let (one, other) = (signal(true), signal(false));
    let cell = counter("cell");
    for is_open in [one, other] {
        let content = move || row().height(50.0).node(cell);
        all.append(Node::new(show(move || is_open.get(), content)));
    }
    let places = [[false, true], [true, true], [true, false], [false, true]].map(|open| {
        one.set(open[0]);
        other.set(open[1]);
        app.settle();
        assert_eq!(app.read(), ["cell 0"]);
        cell.frame().map(|frame| frame.y)
    });
    assert_eq!(places, [0.0, 0.0, 0.0, 0.0].map(Some));
}

#[test]
fn what_fades_out_takes_it_along_and_leaves_it_then() {
    let is_open = signal(true);
    let cell = counter("cell");
    let mut app = Headless::new(400.0, 400.0, 1.0, move || {
        let content = move || row().node(cell).transition(Transition::fade());
        column().fill().child(show(move || is_open.get(), content))
    });
    let opacity = |app: &Headless| {
        let layers = app.scene().layers().iter();
        let words = layers.filter(|layer| !layer.glyphs.is_empty());
        words
            .map(|layer| layer.placement().opacity)
            .fold(0.0, f32::max)
    };
    is_open.set(false);
    app.advance(0.05);
    assert!((0.05..0.95).contains(&opacity(&app)));
    app.tap_at(5.0, 5.0);
    app.settle();
    assert_eq!((opacity(&app), cell.frame()), (0.0, None));
    is_open.set(true);
    app.settle();
    assert_eq!((opacity(&app), app.read()), (1.0, vec!["cell 0".into()]));
    app.tap("cell");
    app.settle();
    assert_eq!(app.read(), ["cell 1"]);
}

#[test]
fn an_element_that_is_not_used_gives_its_nodes_back() {
    let (mut app, all) = screen();
    let [new, shown] = [card(10.0), card(20.0)];
    all.append(shown);
    app.settle();
    drop(column().child(row().node(new)).node(shown).child(row()));
    app.settle();
    assert_eq!([new, shown].map(height), [None; 2]);
    all.append(shown);
    all.append(Node::new(row().node(new)));
    app.settle();
    assert_eq!([new, shown].map(height), [Some(10.0), Some(20.0)]);
}

#[test]
fn a_node_that_is_removed_takes_all_that_is_in_it() {
    let (mut app, all) = screen();
    app.settle();
    let before = nodes_in_use();
    let [inner, waiting] = [card(10.0), card(10.0)];
    let is_open = signal(true);
    let rows = Node::new(list(1, 20.0, move |_| row().node(inner)).height(40.0));
    all.append(rows);
    let holder = Node::new(show(move || is_open.get(), move || row().node(waiting)));
    all.append(holder);
    app.settle();
    is_open.set(false);
    app.settle();
    rows.remove();
    holder.remove();
    app.settle();
    assert_eq!([inner, waiting].map(Node::is_alive), [false, true]);
    waiting.remove();
    app.settle();
    assert_eq!(nodes_in_use(), before);
}

#[test]
fn the_cells_of_rows_that_go_are_there_for_those_that_come() {
    let made: Rc<RefCell<Vec<Node>>> = Rc::default();
    let is_odd = signal(false);
    let pools: [Rc<RefCell<Vec<Node>>>; 2] = Default::default();
    let made_here = Rc::clone(&made);
    let build = move |index: crate::Signal<usize>| -> Element {
        let kind = usize::from(is_odd.get_untracked()) ^ (index.get_untracked() % 2);
        let pooled = pools[kind].borrow_mut().pop();
        let cell = pooled.unwrap_or_else(|| {
            let cell = Node::new(text(["even", "odd"][kind]));
            made_here.borrow_mut().push(cell);
            cell
        });
        let pool = Rc::clone(&pools[kind]);
        on_cleanup(move || pool.borrow_mut().push(cell));
        row().node(cell)
    };
    let mut app = Headless::new(400.0, 80.0, 1.0, move || {
        let kind = move |index: usize| is_odd.get() ^ (index % 2 == 1);
        list(4, 20.0, build).kinds(kind).fill()
    });
    app.settle();
    assert_eq!(app.read(), ["even", "odd", "even", "odd"]);
    is_odd.set(true);
    app.settle();
    assert_eq!(app.read(), ["odd", "even", "odd", "even"]);
    assert_eq!(made.borrow().len(), 4, "each cell went to another row");
}

#[test]
#[should_panic(expected = "a node is in one place")]
fn a_node_is_not_in_two_elements() {
    let node = card(10.0);
    let _first = row().node(node);
    let _second = row().node(node);
}
