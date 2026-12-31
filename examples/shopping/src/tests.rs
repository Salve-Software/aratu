use aratu::net::{Response, respond_with};
use aratu::prelude::*;
use aratu::widgets::{Size, shown};

use super::store::Item;
use super::{look, run, to_buy, words};

fn open() -> Headless {
    Headless::launch(run)
}

fn add(app: &mut Headless, name: &str) {
    app.tap(words::add_an_item());
    app.type_text(name);
    app.press_key(Key::Enter, Modifiers::default());
    app.settle();
}

#[test]
fn an_item_is_added_edited_and_bought() {
    let mut app = open();
    add(&mut app, "Milk");
    add(&mut app, "Bread");
    assert!(app.find("2 to buy").is_some());

    app.tap("Edit");
    app.settle();
    app.tap("+");
    app.tap("+");
    assert!(app.go_back());
    app.settle();
    app.tap("3 × Milk");
    app.settle();
    assert!(app.find("1 to buy").is_some());

    app.relaunch(run);
    assert!(app.find("3 × Milk").is_some());
}

#[test]
fn what_is_bought_can_be_hidden() {
    let mut app = open();
    add(&mut app, "Milk");
    app.tap("Milk");
    app.tap("Settings");
    app.settle();
    app.tap("Hide what is bought");
    app.go_back();
    app.settle();
    assert!(app.find("Milk").is_none());
}

#[test]
fn what_somebody_hid_on_a_phone_is_hidden() {
    let mut replay = Replay::open("tests/hidden.aratu", run);
    replay.play();
    assert!(replay.find("Milk").is_none());
    assert!(replay.find("Bread").is_some());
}

#[test]
fn a_list_is_imported_from_an_address() {
    respond_with(|request| {
        assert_eq!(request.url, "https://tide.example/list.json");
        Ok(Response {
            status: 200,
            body: br#"["Coffee", "Mangoes"]"#.to_vec(),
            ..Response::default()
        })
    });
    let mut app = open();
    app.tap("Settings");
    app.settle();
    app.tap("Import a list");
    app.type_text("https://tide.example/list.json");
    app.tap("Import");
    app.settle();
    assert!(app.find("2 items added").is_some());
    app.go_back();
    app.settle();
    assert!(app.find("Mangoes").is_some());
}

#[test]
fn an_address_where_there_is_no_list_says_so() {
    respond_with(|_| {
        Ok(Response {
            status: 404,
            body: b"<h1>Not found</h1>".to_vec(),
            ..Response::default()
        })
    });
    let mut app = open();
    app.tap("Settings");
    app.settle();
    app.tap("Import");
    app.settle();
    assert!(app.find("the server answered with error 404").is_some());
}

#[test]
fn the_home_screen_has_what_is_left_to_buy() {
    let mut app = open();
    add(&mut app, "Milk");
    add(&mut app, "Bread");
    app.tap("Milk");
    app.settle();
    let widget = shown(look, to_buy, Size::Small);
    assert_eq!(widget.read(), ["1 to buy", "Bread"]);
}

#[test]
fn an_item_of_the_widget_opens_the_app_at_its_screen() {
    let mut app = open();
    add(&mut app, "Milk");
    add(&mut app, "Bread");
    Headless::open_link("shopping://item/2");
    app.settle();
    assert_eq!(app.find("Name").expect("its field").value, "Bread");
    app.go_back();
    app.settle();
    assert!(app.find("2 to buy").is_some());
}

#[test]
fn it_speaks_arabic_and_runs_from_right_to_left() {
    Headless::set_locale("ar");
    let mut app = open();
    add(&mut app, "حليب");
    add(&mut app, "خبز");
    assert!(app.find(&words::to_buy(2)).is_some());
    let settings = app.find("الإعدادات").expect("the button");
    assert!(settings.frame[0] < 60.0, "it is at the end of the bar");
}

#[test]
fn nothing_is_wrong_on_any_phone() {
    explorer::explore(run);
}

fn a_week() -> Vec<Item> {
    let names = [
        "Milk",
        "Bread",
        "Eggs",
        "Olive oil",
        "Coffee",
        "Rice",
        "Soap",
    ];
    let long = ["Tomatoes for the sauce, the small ones from the market"];
    let names = names.iter().chain(&long).cycle().take(24);
    let item = |(at, name): (usize, &&str)| Item {
        id: at as u64 + 1,
        name: (*name).into(),
        count: at as u32 % 4 + 1,
        is_bought: at % 3 == 0,
    };
    names.enumerate().map(item).collect()
}

#[test]
fn nothing_is_wrong_with_a_long_list() {
    let run_with_items = || {
        persisted("items", a_week());
        run()
    };
    assert!(Headless::launch(run_with_items).find("16 to buy").is_some());
    explorer::explore(run_with_items);
}

#[test]
fn nothing_is_wrong_in_arabic() {
    explorer::explore(|| {
        Headless::set_locale("ar");
        run()
    });
}

#[test]
fn the_guide_quotes_this_app() {
    let guide = include_str!("../../../docs/GUIDE.md");
    let sources = [
        include_str!("lib.rs"),
        include_str!("item.rs"),
        include_str!("list.rs"),
        include_str!("settings.rs"),
        include_str!("store.rs"),
        include_str!("tests.rs"),
        include_str!("widget.rs"),
        include_str!("words.rs"),
    ];
    let unindented = |code: &str| -> String {
        let lines = code.lines().map(str::trim);
        lines.collect::<Vec<_>>().join("\n")
    };
    let sources = sources.map(unindented);
    let quotes = guide.split("```rust\n").skip(1);
    let quotes: Vec<_> = quotes
        .map(|rest| rest.split("\n```").next().unwrap_or(""))
        .collect();
    assert!(quotes.len() > 8);
    for quote in quotes {
        let code = unindented(quote);
        let is_quoted = sources.iter().any(|source| source.contains(&code));
        assert!(is_quoted, "not in the app anymore:\n{quote}");
    }
}
