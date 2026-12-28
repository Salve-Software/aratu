use std::time::Duration;

use aratu::net::{Response, respond_after};

use super::{in_light_and_dark, open, run_one, save};

const LENGTH: usize = 3_200_000;

pub(super) fn answer_slowly() {
    respond_after(Duration::from_secs(10), |_| {
        let length = ("Content-Length".into(), LENGTH.to_string());
        Ok(Response {
            status: 200,
            headers: vec![length, ("ETag".into(), "\"7\"".into())],
            body: vec![7; LENGTH],
            ..Response::default()
        })
    });
}

#[test]
fn a_film_comes_is_stopped_goes_on_and_is_deleted() {
    answer_slowly();
    let mut app = open("Films");
    assert!(app.find("Not on this phone").is_some());
    app.tap("Get Low tide");
    app.advance(5.0);
    assert!(app.find("of 3.2 MB").is_some());
    app.tap("Stop Low tide");
    app.settle();
    app.relaunch(|| run_one("Films"));
    assert!(app.find("of 3.2 MB, stopped").is_some());
    app.tap("Go on with Low tide");
    app.advance(12.0);
    app.settle();
    assert!(app.find("On this phone, 3.2 MB").is_some());
    app.tap("Delete Low tide");
    app.settle();
    assert!(app.find("On this phone").is_none());
}

#[test]
fn pictures() {
    in_light_and_dark("Films", |app, look| {
        answer_slowly();
        app.tap("Get Low tide");
        app.advance(11.0);
        app.tap("Get The boat comes in");
        app.advance(6.0);
        save(app, &format!("films-{look}"));
    });
}
