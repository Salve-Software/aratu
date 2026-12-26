//! The items of an `each`, which its children follow.

use crate::{Element, Headless, Signal, column, effect, on_cleanup, signal, text};

type Items = Signal<Vec<(u32, &'static str)>>;

struct Shelf {
    app: Headless,
    items: Items,
    built: Signal<Vec<u32>>,
    gone: Signal<Vec<u32>>,
}

fn shelf(first: Vec<(u32, &'static str)>) -> Shelf {
    let (items, built, gone) = (signal(first), signal(Vec::new()), signal(Vec::new()));
    let book = move |item: Signal<(u32, &'static str)>| -> Element {
        let (id, _) = item.get_untracked();
        built.update(|built| built.push(id));
        on_cleanup(move || gone.update(|gone| gone.push(id)));
        text(move || item.get().1.to_owned())
    };
    let root = move || column().each(move || items.get(), |(id, _)| *id, book);
    Shelf {
        app: Headless::new(300.0, 300.0, 1.0, root),
        items,
        built,
        gone,
    }
}

#[test]
fn an_item_that_changes_is_shown_by_the_same_child() {
    let mut shelf = shelf(vec![(1, "Dune"), (2, "Emma")]);
    shelf.items.update(|items| items[1].1 = "Persuasion");
    shelf.app.settle();
    assert_eq!(shelf.app.read(), ["Dune", "Persuasion"]);

    shelf
        .items
        .set(vec![(2, "Emma"), (3, "Ulysses"), (1, "Dune")]);
    shelf.app.settle();
    assert_eq!(shelf.app.read(), ["Emma", "Ulysses", "Dune"]);
    assert_eq!(
        (shelf.built.get(), shelf.gone.get()),
        (vec![1, 2, 3], vec![])
    );
}

#[test]
fn an_item_that_comes_back_has_a_new_child_with_what_it_is_now() {
    let mut shelf = shelf(vec![(1, "Dune")]);
    for now in [vec![], vec![(1, "Dune Messiah")]] {
        shelf.items.set(now);
        shelf.app.settle();
    }
    assert_eq!(shelf.app.read(), ["Dune Messiah"]);
    assert_eq!((shelf.built.get(), shelf.gone.get()), (vec![1, 1], vec![1]));
}

#[test]
fn an_item_that_changes_before_it_is_shown_has_its_last_form() {
    let mut shelf = shelf(vec![]);
    let items = shelf.items;
    effect(move || {
        if items.with(|items| items == &[(1, "Dun")]) {
            items.set(vec![(1, "Dune")]);
        }
    });
    items.set(vec![(1, "Dun")]);
    shelf.app.settle();
    assert_eq!(shelf.app.read(), ["Dune"]);
    assert_eq!(shelf.built.get(), [1]);
}

#[test]
fn a_value_is_its_own_key() {
    let (names, built) = (signal(vec!["Ana", "Bia"]), signal(0));
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        let name = move |name: &'static str| {
            built.update(|built| *built += 1);
            text(name)
        };
        column().each_value(move || names.get(), name)
    });
    names.set(vec!["Bia", "Caio"]);
    app.settle();
    assert_eq!(
        (app.read(), built.get()),
        (vec!["Bia".into(), "Caio".into()], 3)
    );
}
