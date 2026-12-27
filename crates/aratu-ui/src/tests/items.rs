//! The items of an `each` or a `list_of`, which its children follow, and one of several states.

use crate::{
    Element, Headless, Mistake, Signal, column, effect, list_of, memo, on_cleanup, one_of, signal,
    take_warnings, text,
};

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
    let root = move || column().each(items, |(id, _)| *id, book);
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

#[derive(Clone, Debug, PartialEq)]
enum State {
    Loading,
    There { is_old: bool },
}

#[test]
fn one_of_several_states_is_shown_until_it_is_another_one() {
    let (state, built) = (signal(State::Loading), signal(0));
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        let shown = move |state| {
            built.update(|built| *built += 1);
            match state {
                State::Loading => text("Loading"),
                State::There { is_old } => text(if is_old { "Old" } else { "New" }),
            }
        };
        one_of(move || state.get(), shown)
    });
    assert_eq!(app.read(), ["Loading"]);
    for (now, expected) in [
        (State::There { is_old: true }, ["Old"]),
        (State::There { is_old: false }, ["New"]),
    ] {
        state.set(now);
        state.update(|_| ());
        app.settle();
        assert_eq!(app.read(), expected);
    }
    assert_eq!(built.get(), 3, "once for each");
}

#[test]
fn what_is_shown_of_several_states_is_as_large_as_its_element() {
    let height = |is_filling: bool| {
        let app = Headless::new(300.0, 300.0, 1.0, move || {
            let line = || column().size(40.0, 20.0).accessibility_label("line");
            let part = column().accessibility_label("part").child(line());
            let whole = one_of(|| 1, move |_| column().center().child(line()));
            let whole = if is_filling { whole.flex(1.0) } else { whole };
            column().child(whole).child(part)
        });
        ["line", "part"].map(|name| app.find(name).expect(name).frame[1])
    };
    assert_eq!(
        height(true),
        [130.0, 280.0],
        "in the middle of what is left"
    );
    assert_eq!(height(false), [0.0, 20.0]);
}

#[test]
fn a_row_of_a_list_stays_with_its_item() {
    let items = signal((0..200).map(|id| (id, "tide")).collect::<Vec<_>>());
    let (position, built, gone) = (signal(0.0), signal(0), signal(0));
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        let row = move |item: Signal<(u32, &'static str)>| {
            let (id, _) = item.get_untracked();
            built.update(|built| *built += 1);
            on_cleanup(move || gone.update(|gone| *gone += 1));
            text(move || format!("{id}: {:?}", item.get())).height(50.0)
        };
        list_of(items, |(id, _)| *id, row).fill().position(position)
    });
    app.settle();
    for step in 1..=60 {
        position.set(f64::from(step) * 70.0);
        app.settle();
    }
    for line in app.read() {
        let (built_for, shown) = line.split_once(": ").expect("both");
        assert!(shown.starts_with(&format!("({built_for},")), "{line}");
    }
    let mounted = built.get() - gone.get();
    assert!((6..14).contains(&mounted), "{mounted} of {}", built.get());

    let first = app.read()[0].clone();
    items.update(|items| items.iter_mut().for_each(|(_, what)| *what = "ebb"));
    app.settle();
    assert_eq!(app.read()[0], first.replace("tide", "ebb"));
}

#[test]
fn a_list_takes_its_items_from_a_signal_a_memo_or_a_closure() {
    let names = signal(vec!["Dune", "Emma", "Ulysses"]);
    let short = move || {
        let names = names.get().into_iter();
        names.filter(|name| name.len() < 5).collect::<Vec<_>>()
    };
    let key = |name: &&'static str| *name;
    let builds: [Box<dyn FnOnce() -> Element>; 4] = [
        Box::new(move || list_of(names, key, text)),
        Box::new(move || list_of(memo(short), key, text)),
        Box::new(move || list_of(short, |name| *name, text)),
        Box::new(move || list_of(vec!["Dune"], key, text)),
    ];
    let read = builds.map(|build| {
        let mut app = Headless::new(300.0, 300.0, 1.0, build);
        names.set(vec!["Emma", "Ulysses"]);
        app.settle();
        let read = app.read().join(" ");
        names.set(vec!["Dune", "Emma", "Ulysses"]);
        read
    });
    assert_eq!(read, ["Emma Ulysses", "Emma", "Emma", "Dune"]);
}

#[test]
fn two_items_with_one_key_are_told_with_the_line_of_their_list() {
    let names = signal(vec!["Santos"]);
    for is_list in [true, false] {
        names.set(vec!["Santos", "Ubatuba"]);
        let mut app = Headless::new(400.0, 400.0, 1.0, move || {
            if is_list {
                list_of(names, |name| name.len(), text)
            } else {
                column().each(names, |name| name.len(), text)
            }
        });
        assert!(take_warnings().is_empty());
        names.update(|names| names.push("Paraty"));
        app.settle();
        let warnings = take_warnings();
        assert_eq!(warnings.len(), 1, "{warnings:?}");
        assert_eq!(warnings[0].mistake, Mistake::SameKey);
        let place = warnings[0].place.expect("the line");
        assert!(place.file().ends_with("tests/items.rs"));
    }
}
