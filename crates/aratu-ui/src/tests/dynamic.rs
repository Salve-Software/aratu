use std::cell::Cell;
use std::rc::Rc;

use aratu_scene::{QuadStyle, Rect, Scene};

use super::{BLUE, GREEN, RED, quad_at};
use crate::host::{flush, mounting};
use crate::{Element, Headless, Signal, column, list, mount, row, scroll, show, signal, text};

pub(super) fn framed(between: Element) -> Element {
    column()
        .fill()
        .child(row().height(20.0).background(BLUE))
        .child(between)
        .child(row().height(10.0).background(GREEN))
}

#[test]
fn show_mounts_and_unmounts_its_child_with_the_condition() {
    let mut scene = Scene::new();
    let open = signal(false);
    let panel = show(move || open.get(), || row().height(30.0).background(RED));
    mounting::mount(&mut scene, framed(panel));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(
        quad_at(&scene, 50.0, 25.0).1.fill,
        GREEN,
        "unmounted, it takes no room"
    );

    open.set(true);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(
        quad_at(&scene, 50.0, 25.0),
        (Rect::new(0.0, 20.0, 100.0, 30.0), QuadStyle::fill(RED))
    );
    assert_eq!(
        quad_at(&scene, 50.0, 55.0).1.fill,
        GREEN,
        "the footer made room"
    );

    open.set(false);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(quad_at(&scene, 50.0, 25.0).1.fill, GREEN);
    assert_eq!(
        scene.hit_test(50.0, 55.0),
        None,
        "and nothing is left behind"
    );
}

#[test]
fn what_comes_in_an_element_with_no_size_at_the_corner_of_the_window_shows() {
    let mut scene = Scene::new();
    let open = signal(false);
    let badge = || row().size(20.0, 20.0).absolute().left(30.0).background(RED);
    let anchor = move || column().absolute().left(0.0).child(column().child(badge()));
    let all = column().fill().child(show(move || open.get(), anchor));
    mounting::mount(&mut scene, all);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    open.set(true);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(quad_at(&scene, 40.0, 10.0).0.x, 30.0);
}

#[test]
fn what_show_mounts_paints_between_what_is_around_it() {
    let mut scene = Scene::new();
    let open = signal(false);
    let panel = show(move || open.get(), || row().height(30.0).background(RED));
    mounting::mount(&mut scene, framed(panel));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    open.set(true);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);

    let depth = |y: f32| {
        let layer = scene.hit_test(50.0, y).unwrap().layer;
        scene.order().iter().position(|id| *id == layer).unwrap()
    };
    assert!(depth(10.0) < depth(30.0), "above the header before it");
    assert!(depth(30.0) < depth(55.0), "below the footer after it");
}

#[test]
fn what_show_unmounts_stops_reacting() {
    let mut scene = Scene::new();
    let open = signal(true);
    let color = signal(RED);
    let runs = Rc::new(Cell::new(0));
    let panel = {
        let runs = Rc::clone(&runs);
        show(
            move || open.get(),
            move || {
                let runs = Rc::clone(&runs);
                row().height(30.0).background(move || {
                    runs.set(runs.get() + 1);
                    color.get()
                })
            },
        )
    };
    mounting::mount(&mut scene, framed(panel));
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    color.set(GREEN);
    assert_eq!(runs.get(), 2);

    open.set(false);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    color.set(BLUE);
    assert_eq!(runs.get(), 2, "its effect was disposed with it");

    open.set(true);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert_eq!(runs.get(), 3);
    assert_eq!(
        quad_at(&scene, 50.0, 25.0).1.fill,
        BLUE,
        "built again from now"
    );
}

#[test]
fn mounting_again_takes_the_slots_the_last_time_left() {
    let mut scene = Scene::new();
    let open = signal(true);
    let panel = show(
        move || open.get(),
        || {
            column()
                .background(RED)
                .child(
                    scroll()
                        .height(40.0)
                        .children((0..5).map(|_| row().height(20.0).background(BLUE))),
                )
                .child(list(100, 10.0, |_| row().background(GREEN)).height(30.0))
        },
    );
    mounting::mount(&mut scene, framed(panel));
    flush::flush(&mut scene, 100.0, 200.0, 1.0);
    let layers = scene.layers().len();
    let slots =
        |scene: &Scene| -> usize { scene.layers().iter().map(|layer| layer.quads.slots()).sum() };
    let quads = slots(&scene);
    assert_eq!(
        quad_at(&scene, 50.0, 30.0).1.fill,
        BLUE,
        "a row of the scroll"
    );
    assert_eq!(
        quad_at(&scene, 50.0, 65.0).1.fill,
        GREEN,
        "a row of the list"
    );

    for _ in 0..20 {
        open.set(false);
        flush::flush(&mut scene, 100.0, 200.0, 1.0);
        assert_eq!(quad_at(&scene, 50.0, 25.0).1.fill, GREEN, "only the footer");
        open.set(true);
        flush::flush(&mut scene, 100.0, 200.0, 1.0);
    }

    assert_eq!(scene.layers().len(), layers);
    assert_eq!(slots(&scene), quads);
    assert_eq!(quad_at(&scene, 50.0, 30.0).1.fill, BLUE);
    assert_eq!(quad_at(&scene, 50.0, 65.0).1.fill, GREEN);
}

fn bars(items: Signal<Vec<u32>>, built: Rc<Cell<u32>>) -> Element {
    column()
        .fill()
        .child(row().height(5.0).background(BLUE))
        .each_value(
            move || items.get(),
            move |item| {
                built.set(built.get() + 1);
                row().height(10.0 * item as f32).background(RED)
            },
        )
}

#[test]
fn each_keeps_one_child_per_item_in_the_order_of_the_list() {
    let mut scene = Scene::new();
    let items = signal(vec![1, 2, 3]);
    let built = Rc::new(Cell::new(0));
    mounting::mount(&mut scene, bars(items, Rc::clone(&built)));
    flush::flush(&mut scene, 100.0, 200.0, 1.0);
    let bar = |scene: &Scene, y: f32| quad_at(scene, 50.0, y).0;
    assert_eq!(
        bar(&scene, 2.0),
        Rect::new(0.0, 0.0, 100.0, 5.0),
        "what was there stays first"
    );
    assert_eq!(bar(&scene, 10.0), Rect::new(0.0, 5.0, 100.0, 10.0));
    assert_eq!(bar(&scene, 20.0), Rect::new(0.0, 15.0, 100.0, 20.0));
    assert_eq!(bar(&scene, 40.0), Rect::new(0.0, 35.0, 100.0, 30.0));

    items.set(vec![3, 1]);
    flush::flush(&mut scene, 100.0, 200.0, 1.0);
    assert_eq!(
        bar(&scene, 10.0),
        Rect::new(0.0, 5.0, 100.0, 30.0),
        "3 came first"
    );
    assert_eq!(
        bar(&scene, 40.0),
        Rect::new(0.0, 35.0, 100.0, 10.0),
        "then 1"
    );
    assert_eq!(scene.hit_test(50.0, 50.0), None, "2 left");
    assert_eq!(built.get(), 3, "moving a child does not build it again");

    items.set(vec![3, 4, 1]);
    flush::flush(&mut scene, 100.0, 200.0, 1.0);
    assert_eq!(
        bar(&scene, 40.0),
        Rect::new(0.0, 35.0, 100.0, 40.0),
        "4 in between"
    );
    assert_eq!(bar(&scene, 80.0), Rect::new(0.0, 75.0, 100.0, 10.0));
    assert_eq!(built.get(), 4);
}

#[test]
fn a_node_slot_used_again_keeps_nothing_of_its_last_use() {
    let mut scene = Scene::new();
    let items = signal(Vec::<u32>::new());
    let root = column().fill().each_value(
        move || items.get(),
        |_| {
            row()
                .height(10.0)
                .child(row().width(10.0).background(RED))
                .child(row().width(10.0).background(GREEN))
        },
    );
    mounting::mount(&mut scene, root);
    let show = |scene: &mut Scene, list: Vec<u32>| {
        items.set(list);
        flush::flush(scene, 100.0, 200.0, 1.0);
    };
    show(&mut scene, (0..10).collect());
    show(&mut scene, (0..5).collect());
    show(&mut scene, (20..30).collect());
    show(&mut scene, (25..27).collect());
    assert_eq!(
        quad_at(&scene, 5.0, 15.0).1.fill,
        RED,
        "the second of two rows"
    );
    assert_eq!(quad_at(&scene, 15.0, 15.0).1.fill, GREEN);
    assert_eq!(scene.hit_test(5.0, 25.0), None);

    show(&mut scene, Vec::new());
    assert_eq!(scene.hit_test(5.0, 5.0), None);
    let live: usize = scene.layers().iter().map(|layer| layer.quads.len()).sum();
    assert_eq!(live, 0, "every quad left with its row");
}

#[test]
fn a_child_whose_key_left_stops_reacting_and_frees_its_slots() {
    let mut scene = Scene::new();
    let items = signal(vec![1_u32, 2]);
    let color = signal(RED);
    let runs = Rc::new(Cell::new(0));
    let root = {
        let runs = Rc::clone(&runs);
        column().fill().each_value(
            move || items.get(),
            move |_| {
                let runs = Rc::clone(&runs);
                row().height(10.0).background(move || {
                    runs.set(runs.get() + 1);
                    color.get()
                })
            },
        )
    };
    mounting::mount(&mut scene, root);
    flush::flush(&mut scene, 100.0, 200.0, 1.0);
    assert_eq!(runs.get(), 2);

    items.set(vec![2]);
    flush::flush(&mut scene, 100.0, 200.0, 1.0);
    color.set(GREEN);
    assert_eq!(runs.get(), 3, "only the child that stayed ran again");

    let slots =
        |scene: &Scene| -> usize { scene.layers().iter().map(|layer| layer.quads.slots()).sum() };
    let before = slots(&scene);
    for round in 0..20_u32 {
        items.set(vec![2, 100 + round]);
        flush::flush(&mut scene, 100.0, 200.0, 1.0);
    }
    assert_eq!(
        slots(&scene),
        before,
        "each new child took the slot the last one left"
    );
}

#[test]
fn what_is_shown_or_made_for_each_item_may_be_clipped() {
    let wide = || row().size(90.0, 90.0).shrink(0.0).background(GREEN);
    let is_shown = signal(true);
    let shown = show(is_shown, wide).size(40.0, 30.0).clip();
    let each = column().size(40.0, 30.0).shrink(0.0).clip();
    let each = each.each_value(|| vec![0], move |_| wide());
    let mut scene = Scene::new();
    let root = column().fill().child(shown.shrink(0.0)).child(each);
    mount(&mut scene, root, 100.0, 100.0, 1.0);
    let is_green = |scene: &Scene, x, y| {
        let hit = scene.hit_test(x, y);
        hit.is_some_and(|hit| scene[hit.layer].quads.style(hit.quad).unwrap().fill == GREEN)
    };
    for (x, y, wanted) in [
        (39.0, 29.0, true),
        (41.0, 10.0, false),
        (39.0, 59.0, true),
        (41.0, 40.0, false),
        (39.0, 61.0, false),
    ] {
        assert_eq!(is_green(&scene, x, y), wanted, "at {x}, {y}");
    }
    is_shown.set(false);
    flush::flush(&mut scene, 100.0, 100.0, 1.0);
    assert!(is_green(&scene, 39.0, 29.0), "the other one went up");
    assert!(!is_green(&scene, 39.0, 31.0));
}

#[test]
fn what_is_shown_at_times_may_be_hidden_at_others() {
    let (is_there, is_hidden) = (signal(false), signal(true));
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        let note = show(is_there, || text("a note")).hidden(is_hidden);
        let never = show(is_there, || text("never")).hidden(true);
        column().child(note).child(never).child(text("the end"))
    });
    let turns = [
        (true, true),
        (true, false),
        (true, true),
        (false, true),
        (false, false),
        (true, false),
    ];
    for (there, hidden) in turns {
        is_there.set(there);
        is_hidden.set(hidden);
        app.settle();
        let is_read = app.read().contains(&"a note".to_owned());
        assert_eq!(is_read, there && !hidden, "there {there}, hidden {hidden}");
        assert_eq!(app.read().last().map(String::as_str), Some("the end"));
        assert_eq!(app.read().len(), 1 + usize::from(is_read));
    }
}
