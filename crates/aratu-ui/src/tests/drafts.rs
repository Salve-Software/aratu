use std::cell::RefCell;
use std::rc::Rc;

use aratu_reactive::{Signal, signal};

use crate::host::memory::nodes_in_use;
use crate::{Element, Headless, column, row, show, text};

fn note(words: &str) -> Element {
    row().padding(8.0).child(text(words)).child(text("read"))
}

fn screen(is_open: Signal<bool>, inside: impl Fn() -> Element + 'static) -> Headless {
    Headless::new(400.0, 400.0, 1.0, move || {
        column().child(text("Notes")).child(show(is_open, inside))
    })
}

#[test]
fn an_element_dropped_before_it_is_mounted_leaves_nothing() {
    let is_open = signal(false);
    let _app = screen(is_open, || note("one"));
    let before = nodes_in_use();
    let unused = column().child(note("two")).child(note("three"));
    assert!(nodes_in_use() > before);
    drop(unused);
    assert_eq!(nodes_in_use(), before);
}

#[test]
fn an_element_dropped_by_the_host_itself_leaves_nothing() {
    let (is_open, is_inner_open) = (signal(true), signal(false));
    let kept = Rc::new(RefCell::new(Some(note("kept"))));
    let mut app = screen(is_open, move || {
        let kept = Rc::clone(&kept);
        show(is_inner_open, move || {
            kept.take().unwrap_or_else(|| note("another"))
        })
    });
    assert_eq!(app.read(), ["Notes"]);
    app.restart(|| column().child(text("Notes")));
    app.settle();
    assert_eq!(nodes_in_use(), 2, "the column and its text");
}

#[test]
fn an_element_can_wait_for_long_before_it_is_mounted() {
    let is_open = signal(false);
    let kept = RefCell::new(Some(note("early")));
    let mut app = screen(is_open, move || kept.take().unwrap_or_else(|| note("late")));
    assert_eq!(app.read(), ["Notes"]);
    is_open.set(true);
    app.settle();
    assert_eq!(app.read(), ["Notes", "early", "read"]);
    is_open.set(false);
    app.settle();
    is_open.set(true);
    app.settle();
    assert_eq!(app.read(), ["Notes", "late", "read"]);
}

#[test]
fn an_element_made_before_the_app_is_mounted_in_it() {
    let screen = column().child(note("first")).child(note("second"));
    let mut app = Headless::new(400.0, 400.0, 1.0, move || screen);
    assert_eq!(app.read(), ["first", "read", "second", "read"]);
    let next = column().child(note("third"));
    app.restart(move || next);
    assert_eq!(app.read(), ["third", "read"]);
}

#[test]
#[should_panic(expected = "a text has no children")]
fn a_text_has_no_children() {
    Headless::new(400.0, 400.0, 1.0, || {
        column().child(text("alone").child(text("lost")))
    });
}
