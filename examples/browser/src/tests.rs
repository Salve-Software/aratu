use std::cell::RefCell;
use std::rc::Rc;

use aratu::net::{Method, Response, respond_with};
use aratu::web::{follow_link, post_message, scroll_to_end};
use aratu::{Headless, Key, Modifiers};

use super::*;

fn open() -> Headless {
    let mut app = Headless::new(400.0, 800.0, 1.0, || browsing(|_| {}));
    app.settle();
    app
}

fn serve() -> Rc<RefCell<Vec<Request>>> {
    let asked = Rc::new(RefCell::new(Vec::new()));
    let noted = Rc::clone(&asked);
    respond_with(move |request| {
        noted.borrow_mut().push(request.clone());
        let is_there = !request.url.ends_with("/gone");
        Ok(Response {
            status: if is_there { 200 } else { 404 },
            body: "<title>Crabs</title>".into(),
            ..Response::default()
        })
    });
    asked
}

const COMMAND: Modifiers = Modifiers {
    shift: false,
    alt: false,
    command: true,
};

fn visit(app: &mut Headless, address: &str) {
    app.tap("Search the web by address");
    app.press_key(Key::Character('a'), COMMAND);
    app.type_text(address);
    app.press_key(Key::Enter, Modifiers::default());
    app.settle();
}

#[test]
fn an_address_gets_a_scheme_if_it_has_none() {
    assert_eq!(with_scheme("aratu.dev"), "https://aratu.dev");
    assert_eq!(
        with_scheme("http://localhost:8000"),
        "http://localhost:8000"
    );
}

#[test]
fn a_site_ends_before_its_pages() {
    for address in [
        "https://a.example",
        "https://a.example/b/c",
        "https://a.example?b",
        "https://a.example#b",
    ] {
        assert_eq!(site_of(address), "https://a.example", "{address}");
    }
}

#[test]
fn an_address_with_fields_sends_a_form() {
    let request = request_of(" localhost:8000/check card=7 name=Ana ");
    assert_eq!(request.method, Method::Post);
    assert_eq!(request.url, "https://localhost:8000/check");
    assert_eq!(request.body, b"card=7&name=Ana");
    let request = request_of("aratu.dev");
    assert_eq!(request.headers, [("DNT".to_owned(), "1".to_owned())]);
}

#[test]
fn the_sheet_opens_over_the_page_and_closes() {
    let mut app = open();
    app.tap("More");
    app.settle();
    assert!(app.find("Counting its words").is_some());
    app.tap("Done");
    app.settle();
    assert!(app.find("Done").is_none());
    app.tap("More");
    app.settle();
    assert!(app.go_back());
    app.settle();
    assert!(app.find("Done").is_none());
}

#[test]
fn a_page_apart_stays_within_its_site() {
    let asked = serve();
    let mut app = open();
    visit(&mut app, "https://crabs.example/a");
    app.tap("More");
    app.settle();
    app.tap("Open apart");
    app.settle();
    assert!(app.find("Apart").is_some());
    follow_link("https://herons.example/");
    app.settle();
    assert!(app.find("Stopped before https://herons.example/").is_some());
    app.advance(3.0);
    assert!(app.find("Stopped before").is_none(), "it was read by then");
    follow_link("/b");
    app.settle();
    let asked: Vec<String> = asked
        .take()
        .into_iter()
        .map(|request| request.url)
        .collect();
    assert_eq!(
        asked,
        [
            "https://crabs.example/a",
            "https://crabs.example/a",
            "https://crabs.example/b"
        ]
    );
    app.tap("More");
    app.settle();
    app.tap("Back to the usual page");
    app.settle();
    assert!(app.find("Apart").is_none());
}

#[test]
fn the_home_page_says_who_signed_its_book() {
    let mut app = open();
    post_message("app", "Heron");
    app.settle();
    assert!(app.find("Heron signed the visitors' book").is_some());
    follow_link("mangrove:the-sea");
    app.settle();
    assert!(app.find("Stopped before mangrove:the-sea").is_some());
}

#[test]
fn an_error_of_the_server_is_told() {
    serve();
    let mut app = open();
    visit(&mut app, "https://crabs.example/gone");
    assert!(app.find("The server answered with error 404").is_some());
    visit(&mut app, "https://crabs.example/a");
    assert!(app.find("The server answered").is_none());
}

#[test]
fn there_is_a_way_to_the_end_until_it_is_seen() {
    let mut app = open();
    assert!(app.find("Scroll to the end").is_some());
    assert!(app.find("Scroll to the top").is_none());
    scroll_to_end();
    app.settle();
    assert!(app.find("Scroll to the end").is_none());
    assert!(app.find("Scroll to the top").is_some());
}
