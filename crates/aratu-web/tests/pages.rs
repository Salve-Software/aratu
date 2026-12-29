//! Pages of a headless app, which load from the servers of its test.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use aratu_ui::net::{Request, Response, respond_after, respond_with};
use aratu_ui::{Element, Headless, column, show, signal, spawn, text};
use aratu_web::{Error, Page, answer_scripts_with, follow_link, scroll_to_end};

const LOGIN: &str = "https://login.example/begin";
const TERMS: &str = "https://tides.example/terms";

fn page_of(status: u16, title: &str) -> Response {
    Response {
        status,
        body: format!("<html><title>{title}</title></html>").into(),
        ..Response::default()
    }
}

fn redirect(status: u16, address: &str) -> Response {
    Response {
        status,
        headers: vec![("Location".into(), address.into())],
        ..Response::default()
    }
}

fn path_of(request: &Request) -> &str {
    let path = request.url.splitn(4, '/').nth(3).unwrap_or_default();
    path.split('?').next().unwrap_or_default()
}

type Asked = Rc<RefCell<Vec<Request>>>;

fn serve() -> Asked {
    let asked = Asked::default();
    let noted = Rc::clone(&asked);
    respond_with(move |request| {
        noted.borrow_mut().push(request.clone());
        Ok(match path_of(request) {
            "near" => redirect(302, "/terms"),
            "far" => redirect(302, "https://evil.example/terms"),
            "gone" => page_of(404, "Gone"),
            "loop" => redirect(301, "/loop"),
            path => page_of(200, path),
        })
    });
    asked
}

fn addresses(asked: &Asked) -> Vec<String> {
    asked
        .take()
        .into_iter()
        .map(|request| request.url)
        .collect()
}

fn told(page: Page) -> Element {
    column()
        .child(text(move || page.title()))
        .child(text(move || page.url()))
        .child(text(move || {
            if page.has_loaded() {
                "there"
            } else {
                "not there"
            }
        }))
        .child(text(move || match page.http_error() {
            Some(number) => format!("error {number}"),
            None => "no error".into(),
        }))
        .child(text(move || {
            page.load_error()
                .map_or("loads".into(), |error| error.message)
        }))
}

fn open(make: impl Fn() -> Page + 'static) -> (Headless, Page) {
    let made = signal(None);
    let app = Headless::new(400.0, 800.0, 1.0, move || {
        let page = make();
        made.set(Some(page));
        column().child(told(page)).child(page.element().flex(1.0))
    });
    (app, made.get_untracked().expect("a page"))
}

#[test]
fn a_page_is_there_once_it_has_finished() {
    respond_after(Duration::from_secs(5), |_| Ok(page_of(200, "Terms")));
    let (mut app, page) = open(Page::new);
    app.settle();
    assert!(
        !page.has_loaded() && !page.is_loading(),
        "nothing was asked for"
    );
    page.load(TERMS);
    app.advance(1.0);
    assert!(!page.has_loaded() && page.is_loading());
    app.settle();
    assert!(page.has_loaded() && !page.is_loading());
    page.load(LOGIN);
    assert!(!page.has_loaded(), "the one before it does not count");
}

#[test]
fn a_page_that_the_server_refused_tells_the_number() {
    serve();
    let (mut app, page) = open(|| Page::from_url("https://tides.example/gone"));
    app.settle();
    assert_eq!(page.http_error(), Some(404));
    assert!(page.has_loaded(), "it is shown");
    assert_eq!(page.load_error(), None);
    follow_link("/terms");
    app.settle();
    assert_eq!(page.http_error(), None);
    page.go_back();
    app.settle();
    assert_eq!(page.http_error(), Some(404));
}

#[test]
fn a_page_with_no_server_tells_why() {
    let (mut app, page) = open(|| Page::from_url(TERMS));
    app.settle();
    let error = page.load_error().expect("no server is there");
    assert_eq!(error.url, TERMS);
    assert!(!page.has_loaded() && !page.is_loading());
    serve();
    page.load("https://tides.example/loop");
    app.settle();
    let error = page.load_error().expect("it goes round and round");
    assert_eq!(error.message, "it was redirected too often");
}

#[test]
fn a_page_is_asked_with_headers_or_by_a_form() {
    let asked = serve();
    let (mut app, page) = open(|| {
        let page = Page::new();
        page.load(Request::get("https://tides.example/near").header("Authorization", "Bearer 7"));
        page
    });
    app.settle();
    let requests = asked.take();
    let header = ("Authorization".to_owned(), "Bearer 7".to_owned());
    assert_eq!(requests.len(), 2);
    assert!(
        requests
            .iter()
            .all(|request| request.headers == [header.clone()])
    );
    page.load(Request::post("https://bank.example/check", "").form([("card", "7")]));
    app.settle();
    assert_eq!(asked.borrow()[0].body, b"card=7");
    assert_eq!(page.title(), "check");
}

#[test]
fn the_headers_of_a_request_are_not_for_another_site() {
    let asked = serve();
    let (mut app, _) = open(|| {
        let page = Page::new();
        let request = Request::get("https://tides.example/far").header("Authorization", "Bearer 7");
        page.load(request.header("X-Api-Key", "7"));
        page
    });
    app.settle();
    let requests = asked.take();
    assert_eq!(requests[1].url, "https://evil.example/terms");
    assert!(requests[1].headers.is_empty());
}

#[test]
fn a_page_goes_back_and_forward() {
    serve();
    let (mut app, page) = open(|| Page::from_url(TERMS));
    app.settle();
    follow_link("/help");
    app.settle();
    follow_link("/more");
    app.settle();
    page.go_back();
    app.settle();
    page.go_back();
    app.settle();
    assert_eq!((page.title(), page.can_go_back()), ("terms".into(), false));
    page.go_back();
    app.settle();
    assert_eq!(page.title(), "terms");
    page.go_forward();
    app.settle();
    assert_eq!((page.title(), page.can_go_forward()), ("help".into(), true));
    follow_link("/other");
    app.settle();
    assert!(!page.can_go_forward(), "another way was taken");
}

#[test]
fn a_button_comes_at_the_end_of_the_terms() {
    serve();
    let mut app = Headless::new(400.0, 800.0, 1.0, || {
        let page = Page::from_url(TERMS);
        column()
            .child(page.element().flex(1.0))
            .child(show(move || page.has_reached_end(), || text("I agree")))
    });
    app.settle();
    assert!(app.read().is_empty());
    scroll_to_end();
    app.settle();
    assert_eq!(app.read(), ["I agree"]);
    follow_link("/more-terms");
    app.settle();
    assert!(app.read().is_empty(), "these were not read");
}

#[test]
fn a_page_of_text_has_the_address_that_it_is_given() {
    let asked = serve();
    let (mut app, page) = open(|| {
        let page = Page::new();
        page.load_html_at("<title>Help</title>", "https://tides.example/help/");
        page
    });
    app.settle();
    assert_eq!(
        (page.url(), page.title()),
        ("https://tides.example/help/".into(), "Help".into())
    );
    follow_link("low");
    app.settle();
    assert_eq!(
        addresses(&asked),
        ["https://tides.example/help/low"],
        "only that is asked"
    );
}

#[test]
fn a_test_answers_the_scripts_of_an_app() {
    serve();
    let count = signal(None);
    answer_scripts_with(|script| match script {
        "document.links.length" => Ok("7".into()),
        other => Err(Error::Script(format!("{other} is not known"))),
    });
    let (mut app, page) = open(|| Page::from_url(TERMS));
    app.settle();
    spawn(async move { count.set(Some(page.evaluate("document.links.length").await)) });
    app.settle();
    assert_eq!(count.get(), Some(Ok("7".into())));
}

#[test]
#[should_panic(expected = "has not loaded")]
fn nobody_taps_a_link_of_a_page_that_is_not_there() {
    respond_after(Duration::from_secs(5), |_| Ok(page_of(200, "Terms")));
    let (_app, _) = open(|| Page::from_url(TERMS));
    follow_link("/help");
}

#[test]
#[should_panic(expected = "no page is on the screen")]
fn a_page_that_is_gone_has_no_links() {
    serve();
    let is_open = signal(true);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        column().child(show(is_open, || Page::from_url(TERMS).element()))
    });
    app.settle();
    is_open.set(false);
    app.settle();
    follow_link("/help");
}

#[cfg(debug_assertions)]
mod mistakes {
    use super::*;

    #[test]
    #[should_panic(expected = "for Android has no other way")]
    fn a_page_is_not_asked_by_json() {
        let _ = open(|| {
            let page = Page::new();
            page.load(Request::post(TERMS, "{}").header("Content-Type", "application/json"));
            page
        });
    }
}
