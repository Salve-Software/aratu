//! What a row, an item or a view reads in a node ends with it, and the rest goes on with the node.

use std::cell::RefCell;
use std::rc::Rc;

use super::screen;
use crate::{
    Element, Headless, Node, Signal, Stack, column, list, overlay, row, show, signal, stack, text,
};

type Log = Rc<RefCell<Vec<String>>>;

// Tells each time that it is read, by a signal of its own and by one of the app.
fn teller(name: String, log: &Log, turn: Signal<u32>) -> Element {
    let (own, log) = (signal(1), Rc::clone(log));
    text(move || {
        let told = format!("{name} {}", turn.get() + own.get());
        log.borrow_mut().push(told.clone());
        told
    })
}

fn after(app: &mut Headless, log: &Log, turn: Signal<u32>) -> Vec<String> {
    app.settle();
    log.borrow_mut().clear();
    turn.update(|turn| *turn += 1);
    app.settle();
    log.borrow().clone()
}

#[test]
fn what_an_item_reads_ends_with_it() {
    let (mut app, all) = screen();
    let (log, turn) = (Log::default(), signal(0));
    let (count, items, is_open) = (signal(2_usize), signal(vec![1, 2]), signal(true));
    let logs = [(); 3].map(|()| Rc::clone(&log));
    let node = Node::build(move || {
        let [of_rows, of_items, of_view] = logs;
        let row_of = move |index: Signal<usize>| {
            teller(format!("row {}", index.get_untracked()), &of_rows, turn)
        };
        let item = move |item: i32| teller(format!("item {item}"), &of_items, turn);
        let view = move || column().child(teller("view".into(), &of_view, turn));
        column()
            .child(list(move || count.get(), 20.0, row_of).height(60.0))
            .child(column().each(move || items.get(), |item| *item, item))
            .child(show(move || is_open.get(), view))
    });
    all.append(node);
    assert_eq!(after(&mut app, &log, turn).len(), 5);
    count.set(1);
    items.set(vec![2]);
    is_open.set(false);
    let mut left = after(&mut app, &log, turn);
    left.sort();
    assert_eq!(left, ["item 2 3", "row 0 3"]);
}

#[test]
fn a_view_in_another_ends_with_it() {
    let (mut app, all) = screen();
    let (log, turn, is_open) = (Log::default(), signal(0), signal(true));
    let inside = Rc::clone(&log);
    let node = Node::build(move || {
        let outer = move || {
            let log = Rc::clone(&inside);
            let inner = move || teller("inner".into(), &log, turn);
            column().child(show(|| true, inner))
        };
        column().child(show(move || is_open.get(), outer))
    });
    all.append(node);
    assert_eq!(after(&mut app, &log, turn), ["inner 2"]);
    is_open.set(false);
    assert!(after(&mut app, &log, turn).is_empty());
}

#[test]
fn what_is_beside_the_items_goes_on_when_the_row_of_the_node_ends() {
    let (mut app, all) = screen();
    let (log, turn, is_open) = (Log::default(), signal(0), signal(true));
    let [beside, view, sheet] = [(); 3].map(|()| Rc::clone(&log));
    let node = Node::build(move || {
        let view = move || teller("view".into(), &view, turn);
        let sheet = move || teller("sheet".into(), &sheet, turn);
        column()
            .child(teller("beside".into(), &beside, turn))
            .child(show(|| true, view))
            .child(overlay(|| true, sheet))
            .each(|| vec![1], |item| *item, |_| row())
    });
    all.append(Node::new(show(
        move || is_open.get(),
        move || row().node(node),
    )));
    app.settle();
    is_open.set(false);
    app.settle();
    all.append(node);
    let mut left = after(&mut app, &log, turn);
    left.sort();
    assert_eq!(left, ["beside 2", "sheet 2", "view 2"]);
}

#[test]
fn a_node_beside_the_items_that_went_elsewhere_stays_there() {
    let (mut app, all) = screen();
    let (items, node) = (signal(vec![1, 2]), Node::new(text("node")));
    let each = column().node(node).each(
        move || items.get(),
        |item| *item,
        |item| text(format!("item {item}")),
    );
    all.append(Node::new(each));
    app.settle();
    assert_eq!(app.read(), ["node", "item 1", "item 2"]);
    all.append(node);
    items.set(vec![2, 1]);
    app.settle();
    assert_eq!(app.read(), ["item 2", "item 1", "node"]);
}

#[test]
fn a_page_that_is_popped_reads_nothing_more() {
    let (mut app, all) = screen();
    let (log, turn) = (Log::default(), signal(0));
    let pages = Rc::new(RefCell::new(None));
    let (given, inside) = (Rc::clone(&pages), Rc::clone(&log));
    let node = Node::build(move || {
        let screens = Stack::new("home");
        *given.borrow_mut() = Some(screens);
        let page = move |name: &'static str| {
            let shift = teller(name.into(), &inside, turn);
            column()
                .child(shift)
                .offset(move || [turn.get() as f32, 0.0])
        };
        column().fill().child(stack(screens, page))
    });
    all.append(node);
    app.settle();
    let screens = pages.borrow().expect("it was made");
    screens.push("detail");
    app.settle();
    screens.pop();
    app.settle();
    assert_eq!(after(&mut app, &log, turn), ["home 2"]);
}
