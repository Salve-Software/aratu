//! A layer comes with the first thing painted in it, and goes where its element is among the others.

use aratu_scene::Scene;

use super::quad_at;
use crate::{Element, Headless, Rgba, Signal, column, overlay, row, show, signal};

const SIDE: f32 = 100.0;
const COUNT: usize = 4;

fn color(at: usize) -> Rgba {
    Rgba::rgb(10 + at as u8, 0, 0)
}

fn on_top(scene: &Scene) -> Option<usize> {
    scene.hit_test(50.0, 50.0)?;
    let red = quad_at(scene, 50.0, 50.0).1.fill.0[0];
    Some(usize::from(red) - 10)
}

fn sheet(at: usize) -> Element {
    row()
        .size(SIDE, SIDE)
        .background(color(at))
        .offset([0.0, 0.0])
}

fn all_over_the_place(open: Signal<[bool; COUNT]>) -> Element {
    let is_open = move |at: usize| move || open.get()[at];
    let place = || column().absolute().inset(0.0);
    let behind_wrappers = column().clip().child(
        column()
            .offset([0.0, 0.0])
            .child(show(is_open(1), || sheet(1))),
    );
    column()
        .fill()
        .child(place().child(show(is_open(0), || sheet(0))))
        .child(place().child(overlay(is_open(3), || sheet(3))))
        .child(place().child(behind_wrappers))
        .child(place().child(show(is_open(2), || sheet(2))))
}

fn orders() -> Vec<[usize; COUNT]> {
    let all = (0..COUNT.pow(COUNT as u32))
        .map(|number| std::array::from_fn(|place| number / COUNT.pow(place as u32) % COUNT));
    let has_every = |order: &[usize; COUNT]| (0..COUNT).all(|at| order.contains(&at));
    all.filter(has_every).collect()
}

#[test]
fn what_opens_or_closes_in_any_order_is_painted_in_the_order_of_the_tree() {
    for opening in orders() {
        for closing in [[0, 1, 2, 3], [3, 1, 0, 2], [2, 3, 1, 0]] {
            let open = signal([false; COUNT]);
            let mut app = Headless::new(SIDE, SIDE, 1.0, move || all_over_the_place(open));
            for (at, is_open) in opening
                .map(|at| (at, true))
                .into_iter()
                .chain(closing.map(|at| (at, false)))
            {
                open.update(|open| open[at] = is_open);
                app.settle();
                let highest = (0..COUNT).rev().find(|at| open.get()[*at]);
                assert_eq!(on_top(app.scene()), highest, "{opening:?}, {closing:?}");
            }
        }
    }
}

fn item_that_opens(open: Signal<[bool; COUNT]>, at: usize) -> Element {
    let content = show(move || open.get()[at], move || sheet(at));
    let moved = column().offset([0.0, 0.0]).child(content);
    moved.height(0.0).shrink(0.0)
}

fn expect_items_to_open_in_order(item: impl Fn(Signal<[bool; COUNT]>, usize) -> Element + 'static) {
    let (items, open) = (signal(vec![0, 1, 2]), signal([false; COUNT]));
    let mut app = Headless::new(SIDE, SIDE, 1.0, move || {
        let item = move |at: usize| item(open, at);
        column().fill().each(move || items.get(), |at| *at, item)
    });
    for order in [vec![2, 0, 1], vec![1, 2, 0], vec![0, 1, 2], vec![2, 1]] {
        items.set(order.clone());
        app.settle();
        assert_eq!(on_top(app.scene()), None);
        for at in &order {
            open.update(|open| open[*at] = true);
            app.settle();
        }
        assert_eq!(on_top(app.scene()), order.last().copied());
        open.set([false; COUNT]);
        app.settle();
    }
}

#[test]
fn what_opens_in_a_list_stays_with_its_item_in_a_new_order() {
    expect_items_to_open_in_order(item_that_opens);
}

#[test]
fn what_opens_under_the_rest_of_an_item_stays_with_it_in_a_new_order() {
    expect_items_to_open_in_order(|open, at| {
        let mark = row().size(2.0, 2.0).background(color(at));
        let all = column().offset([0.0, 0.0]).child(item_that_opens(open, at));
        all.child(mark).height(0.0).shrink(0.0)
    });
}

#[test]
fn what_paints_nothing_takes_no_layer() {
    let open = signal(false);
    let mut app = Headless::new(SIDE, SIDE, 1.0, move || {
        let moved = || column().offset([0.0, 0.0]).opacity(0.5);
        let hidden = || show(move || open.get(), || sheet(0));
        let row = move || column().clip().child(moved().child(hidden()));
        column().fill().children((0..5).map(move |_| row()))
    });
    let window = app.scene().order().len();
    assert_eq!(window, 1);
    open.set(true);
    app.settle();
    assert_eq!(app.scene().order().len(), window + 5);
    open.set(false);
    app.settle();
    assert_eq!(app.scene().order().len(), window);
}
