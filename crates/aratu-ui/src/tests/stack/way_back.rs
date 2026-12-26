//! Which screens have another one under them.

use crate::{Element, Headless, Stack, has_way_back, overlay, signal, stack, tabs, text};

fn told(name: &'static str) -> Element {
    let has_way = has_way_back();
    text(move || format!("{name}: {}", has_way.get()))
}

fn open(root: impl FnOnce() -> Element + 'static) -> Headless {
    let mut app = Headless::new(300.0, 300.0, 1.0, root);
    app.settle();
    app
}

#[test]
fn a_screen_has_a_way_back_while_another_one_is_under_it() {
    let nav = Stack::new("home");
    let mut app = open(move || stack(nav, told));
    assert_eq!(app.read(), ["home: false"]);
    nav.push("order");
    app.settle();
    assert_eq!(app.read(), ["order: true"]);
    nav.set(["order"]);
    app.settle();
    assert_eq!(app.read(), ["order: false"], "it is the first one now");
}

#[test]
fn what_is_inside_of_a_screen_has_the_way_back_of_the_screen() {
    let outer = Stack::with_screens("home", ["order"]);
    let app = open(move || {
        stack(outer, |_| {
            let inner = Stack::new("step");
            tabs(signal(0), 1, move |_| stack(inner, told))
        })
    });
    assert_eq!(app.read(), ["step: true"]);
}

#[test]
fn what_is_over_the_app_has_no_screen_under_it() {
    let nav = Stack::with_screens("home", ["order"]);
    let app = open(move || stack(nav, |name| overlay(name == "order", || told("menu"))));
    assert_eq!(app.read(), ["menu: false"]);
}
