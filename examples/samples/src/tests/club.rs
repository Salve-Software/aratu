use aratu::net::{Error, Request, Response, respond_once, respond_with};
use aratu::system::opened;
use aratu::web::follow_link;

use super::{in_light_and_dark, open, run_one, save};

fn answer_to(request: &Request) -> Response {
    let is_right = request.body == b"code=4-7";
    let (status, body) = match &request.url["https://club.example".len()..] {
        "/sign-in" => (200, "<title>Sign in</title>"),
        "/allow" => (302, ""),
        "/key" if is_right => (200, "\"key-of-ana\""),
        _ => (403, ""),
    };
    let place = "my-club://signed-in?code=4-7";
    Response {
        status,
        headers: vec![("Location".into(), place.into())],
        body: body.into(),
        ..Response::default()
    }
}

pub(super) fn open_its_site() {
    respond_with(|request| Ok(answer_to(request)));
}

#[test]
fn a_member_signs_in_on_the_page_of_the_club() {
    open_its_site();
    let mut app = open("Club");
    app.tap("Sign in");
    app.settle();
    follow_link("/allow");
    app.settle();
    assert!(app.find("Ana, Bo and you").is_some(), "{:?}", app.read());
    app.relaunch(|| run_one("Club"));
    app.settle();
    assert!(app.find("Ana, Bo and you").is_some(), "the key is kept");
    app.tap("Sign out");
    app.settle();
    assert!(app.find("Members know.").is_some());
}

#[test]
fn a_link_out_of_the_club_opens_in_the_browser() {
    open_its_site();
    let mut app = open("Club");
    app.tap("Sign in");
    app.settle();
    follow_link("https://weather.example/today");
    app.settle();
    assert_eq!(opened(), ["https://weather.example/today"]);
}

#[test]
fn a_club_that_does_not_answer_is_asked_again() {
    open_its_site();
    respond_once(|_| Err(Error::Unreachable));
    let mut app = open("Club");
    app.tap("Sign in");
    app.settle();
    assert!(app.find("The club does not answer").is_some());
    app.tap("Try again");
    app.settle();
    follow_link("/allow");
    respond_once(|_| Err(Error::Unreachable));
    app.settle();
    assert!(
        app.find("The club does not answer").is_some(),
        "no key came"
    );
}

#[test]
fn pictures() {
    in_light_and_dark("Club", |app, look| {
        save(app, &format!("club-{look}"));
        app.tap("Sign in");
        app.settle();
        save(app, &format!("club-failed-{look}"));
    });
}
