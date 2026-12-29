//! Pages of a headless app, which load from the servers of its test.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::Duration;

use aratu_system::{open_url, opened};
use aratu_ui::net::{Request, Response, respond_after, respond_with};
use aratu_ui::{Element, Headless, Signal, column, show, signal, sleep, spawn, text};
use aratu_web::{Error, Page, answer_scripts_with, follow_link, post_message, scroll_to_end};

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
            "allow" => redirect(302, "my-app://signed-in?code=4-7&state=x"),
            "near" => redirect(302, "/terms"),
            "far" => redirect(302, "https://evil.example/terms"),
            "moved" => redirect(307, "https://evil.example/terms"),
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

fn sign_in(user: Signal<String>) -> Element {
    let page = Page::private();
    page.stop_at(["my-app://signed-in"], move |address| {
        let code = address
            .split(['=', '&'])
            .nth(1)
            .unwrap_or_default()
            .to_owned();
        user.set(String::new());
        spawn(async move {
            sleep(Duration::from_secs(1)).await;
            user.set(format!("Ana by {code}"));
        });
    });
    page.load(LOGIN);
    page.element().flex(1.0)
}

#[test]
fn an_app_that_signs_in_by_a_page_is_tested_whole() {
    let asked = serve();
    let user = signal("nobody".to_owned());
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let is_out = move || user.get() == "nobody";
        column()
            .child(text(user))
            .child(show(is_out, move || sign_in(user)).flex(1.0))
    });
    app.settle();
    assert_eq!(app.read(), ["nobody"]);
    follow_link("/allow");
    app.settle();
    app.advance(1.0);
    assert_eq!(
        app.read(),
        ["Ana by 4-7"],
        "what it began goes on after the page is gone"
    );
    assert_eq!(addresses(&asked), [LOGIN, "https://login.example/allow"]);
}

#[test]
fn a_page_stays_within_its_site_and_the_rest_opens_elsewhere() {
    let asked = serve();
    let (mut app, page) = open(|| {
        let page = Page::from_url(TERMS);
        page.stay_within(["https://tides.example"], open_url);
        page
    });
    app.settle();
    follow_link("https://boats.example/a");
    app.settle();
    follow_link("https://boats.example/a");
    app.settle();
    assert_eq!(opened(), ["https://boats.example/a"; 2], "each tap counts");
    assert_eq!(page.url(), TERMS);
    follow_link("/help");
    app.settle();
    assert_eq!(
        (page.url(), page.title()),
        ("https://tides.example/help".into(), "help".into())
    );
    assert_eq!(addresses(&asked), [TERMS, "https://tides.example/help"]);
}

#[test]
fn a_redirect_does_not_lead_out_of_a_site() {
    let asked = serve();
    let caught = signal(Vec::new());
    let (mut app, page) = open(move || {
        let page = Page::from_url(TERMS);
        page.stay_within(["https://tides.example"], move |address| {
            caught.update(|all| all.push(address.to_owned()));
        });
        page
    });
    app.settle();
    for link in ["/far", "/moved"] {
        follow_link(link);
        app.settle();
        assert_eq!(page.url(), TERMS, "{link}");
        assert!(page.has_loaded(), "the page before it is still there");
    }
    assert_eq!(caught.get(), ["https://evil.example/terms"; 2]);
    assert!(!addresses(&asked).iter().any(|url| url.contains("evil")));
    follow_link("/near");
    app.settle();
    assert_eq!(page.url(), TERMS);
}

#[test]
fn what_the_app_loads_is_free_and_where_it_leads_is_not() {
    serve();
    let caught = signal(Vec::new());
    let (mut app, page) = open(move || {
        let page = Page::new();
        page.stay_within(["https://pay.example"], move |address| {
            caught.update(|all| all.push(address.to_owned()));
        });
        page
    });
    page.load(TERMS);
    app.settle();
    assert_eq!((page.url(), caught.get().len()), (TERMS.into(), 0));
    page.load("https://shop.example/far");
    app.settle();
    assert_eq!(caught.get(), ["https://evil.example/terms"]);
    assert!(!page.has_loaded(), "what was asked for is not there");
}

#[test]
fn a_rule_holds_each_time_that_the_page_is_shown() {
    serve();
    let (is_shown, stops) = (signal(true), signal(0));
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let page = Page::from_url(TERMS);
        page.stop_at(["my-app:"], move |_| stops.update(|count| *count += 1));
        column().child(show(is_shown, move || page.element()))
    });
    app.settle();
    for count in 1..=3 {
        follow_link("/allow");
        app.settle();
        assert_eq!(stops.get(), count);
        is_shown.set(false);
        app.settle();
        is_shown.set(true);
        app.settle();
    }
}

#[test]
fn an_address_is_for_the_first_rule_that_catches_it() {
    serve();
    let told = signal(Vec::new());
    let (mut app, _) = open(move || {
        let page = Page::from_url(TERMS);
        let note = move |by: &'static str| move |_: &str| told.update(|all| all.push(by));
        page.stop_at(["https://tides.example/done", "my-app:"], note("stop"));
        page.stay_within(["https://tides.example"], note("stay"));
        page
    });
    app.settle();
    for link in ["/allow", "/done", "https://boats.example/", "/help"] {
        follow_link(link);
        app.settle();
    }
    assert_eq!(told.get(), ["stop", "stop", "stay"]);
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
fn only_the_sites_that_the_app_names_say_something() {
    serve();
    let heard = signal(Vec::new());
    let (mut app, _) = open(move || {
        let page = Page::from_url(TERMS);
        page.on_message(
            "app",
            ["https://*.boats.example", "https://tides.example"],
            move |text| {
                heard.update(|all| all.push(text.to_owned()));
            },
        );
        page
    });
    app.settle();
    post_message("app", "low");
    for (link, text) in [
        ("https://evil.example/a", "not I"),
        ("https://a.boats.example/", "high"),
    ] {
        follow_link(link);
        app.settle();
        post_message("app", text);
    }
    app.settle();
    assert_eq!(heard.get(), ["low", "high"]);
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
fn a_place_in_the_page_is_no_other_page() {
    let asked = serve();
    let (mut app, page) = open(|| Page::from_url(TERMS));
    app.settle();
    page.load(format!("{TERMS}#low"));
    assert!(page.has_loaded());
    app.settle();
    follow_link("#high");
    app.settle();
    assert!(page.has_loaded() && page.can_go_back());
    assert_eq!(page.url(), "https://tides.example/terms#high");
    assert_eq!(addresses(&asked), [TERMS], "nobody is asked for a place");
    page.load(TERMS);
    assert!(!page.has_loaded(), "without one it loads again");
}

#[test]
fn a_text_with_an_address_has_places() {
    let asked = serve();
    let (mut app, page) = open(|| {
        let page = Page::new();
        page.load_html_at("<title>Help</title>", "https://tides.example/help");
        page
    });
    app.settle();
    page.load("https://tides.example/help#low");
    app.settle();
    assert_eq!((page.title(), page.has_loaded()), ("Help".into(), true));
    assert!(addresses(&asked).is_empty());
}

#[test]
fn a_page_that_is_shown_again_has_to_load() {
    serve();
    let is_open = signal(true);
    let made = signal(None);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let page = Page::from_url(TERMS);
        made.set(Some(page));
        column().child(show(is_open, move || page.element()))
    });
    app.settle();
    let page = made.get_untracked().expect("a page");
    assert!(page.has_loaded());
    is_open.set(false);
    app.settle();
    respond_after(Duration::from_secs(1), |_| Ok(page_of(200, "Terms")));
    is_open.set(true);
    app.advance(0.1);
    assert!(!page.has_loaded(), "a new view has nothing yet");
    app.settle();
    assert!(page.has_loaded());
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
    #[should_panic(expected = "\"pay.example\" names no place of the web: it begins with a scheme")]
    fn a_place_has_a_scheme() {
        let _ = open(|| {
            let page = Page::new();
            page.stay_within(["pay.example"], |_| ());
            page
        });
    }

    #[test]
    #[should_panic(expected = "leave out the path")]
    fn a_path_says_nothing() {
        let _ = open(|| {
            let page = Page::new();
            page.on_message("app", ["https://tides.example/help"], |_| ());
            page
        });
    }

    #[test]
    #[should_panic(expected = "another `on_message` of this page has it")]
    fn a_name_is_for_one() {
        let _ = open(|| {
            let page = Page::new();
            page.on_message("app", ["https://tides.example"], |_| ());
            page.on_message("app", ["https://boats.example"], |_| ());
            page
        });
    }

    #[test]
    #[should_panic(expected = "for Android has no other way")]
    fn a_page_is_not_asked_by_json() {
        let _ = open(|| {
            let page = Page::new();
            page.load(Request::post(TERMS, "{}").header("Content-Type", "application/json"));
            page
        });
    }

    #[test]
    #[should_panic(expected = "for Android has no other way")]
    fn a_page_is_not_asked_with_a_file() {
        let _ = open(|| {
            let page = Page::new();
            page.load(Request::get(TERMS).body(Path::new("boat.jpg")));
            page
        });
    }

    #[test]
    #[should_panic(expected = "a private `Page` was made in a handler")]
    fn a_private_page_ends_with_a_screen() {
        let _ = Page::private();
    }

    #[test]
    #[should_panic(expected = "no `on_message` of the page has the name \"other\"")]
    fn a_page_speaks_by_a_name_that_the_app_knows() {
        serve();
        let (mut app, _) = open(|| {
            let page = Page::from_url(TERMS);
            page.on_message("app", ["https://tides.example"], |_| ());
            page
        });
        app.settle();
        post_message("other", "low");
    }
}
