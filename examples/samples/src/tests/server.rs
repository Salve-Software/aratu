use std::cell::Cell;
use std::rc::Rc;

use aratu::net::{Error, Response, respond_with};
use aratu::prelude::*;

use super::{in_light_and_dark, open, run_one, save};

pub(super) const HARBORS: &str = r#"[
    {"id": 1, "name": "Santos", "level": 1.4},
    {"id": 2, "name": "Paraty", "level": 0.9}
]"#;

pub(super) fn answer_with(status: u16, body: &'static str) -> Rc<Cell<u32>> {
    let asked = Rc::new(Cell::new(0));
    let count = Rc::clone(&asked);
    respond_with(move |request| {
        assert_eq!(request.url, "https://tides.example/harbors.json");
        count.set(count.get() + 1);
        Ok(Response {
            status,
            body: body.into(),
            ..Response::default()
        })
    });
    asked
}

fn go_offline() {
    respond_with(|_| Err(Error::Unreachable));
}

fn pull(app: &mut Headless) {
    app.drag([200.0, 200.0], [200.0, 500.0], 0.4);
}

#[test]
fn it_says_that_it_loads_until_the_answer_is_there() {
    answer_with(200, HARBORS);
    let mut app = open("Server");
    assert!(app.find("Loading").is_some());
    app.settle();
    assert!(app.find("Loading").is_none());
    assert!(app.find("Santos").is_some() && app.find("0.9 m").is_some());
}

#[test]
fn a_server_that_does_not_answer_can_be_asked_again() {
    go_offline();
    let mut app = open("Server");
    app.settle();
    assert!(app.find("The server does not answer").is_some());
    assert!(app.find("the server is unreachable").is_some());
    answer_with(200, HARBORS);
    app.tap("Try again");
    app.settle();
    assert!(app.find("Santos").is_some());
}

#[test]
fn an_error_of_the_server_is_no_answer() {
    answer_with(500, "Sorry");
    let mut app = open("Server");
    app.settle();
    assert!(app.find("the server answered with error 500").is_some());
}

#[test]
fn no_harbors_is_not_an_error() {
    answer_with(200, "[]");
    let mut app = open("Server");
    app.settle();
    assert!(app.find("There are no harbors yet").is_some());
    app.tap("Look again");
    assert!(app.find("Loading").is_some());
}

#[test]
fn without_a_network_it_shows_what_is_on_the_disk() {
    answer_with(200, HARBORS);
    let mut app = open("Server");
    app.settle();
    go_offline();
    app.relaunch(|| run_one("Server"));
    assert!(app.find("Santos").is_some(), "before the server is heard");
    app.settle();
    assert!(app.find("Santos").is_some());
    assert!(app.find("This is from the last time").is_some());
}

#[test]
fn a_pull_asks_again() {
    let asked = answer_with(200, HARBORS);
    let mut app = open("Server");
    app.settle();
    pull(&mut app);
    app.settle();
    assert_eq!(asked.get(), 2);
    assert!(app.find("Loading").is_none());
}

#[test]
fn it_asks_again_when_the_app_comes_back() {
    let asked = answer_with(200, HARBORS);
    let mut app = open("Server");
    app.settle();
    app.set_app_state(AppState::Hidden);
    app.set_app_state(AppState::Active);
    app.settle();
    assert_eq!(asked.get(), 2);
}

#[test]
fn pictures() {
    answer_with(200, HARBORS);
    in_light_and_dark("Server", |app, look| {
        save(app, &format!("server-loading-{look}"));
        app.settle();
        save(app, &format!("server-{look}"));
        go_offline();
        pull(app);
        app.settle();
        save(app, &format!("server-offline-{look}"));
        answer_with(200, HARBORS);
    });
    go_offline();
    in_light_and_dark("Server", |app, look| {
        app.settle();
        save(app, &format!("server-failed-{look}"));
    });
    answer_with(200, "[]");
    in_light_and_dark("Server", |app, look| {
        app.settle();
        save(app, &format!("server-empty-{look}"));
    });
}
