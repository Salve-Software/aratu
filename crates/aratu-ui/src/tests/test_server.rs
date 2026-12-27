//! Servers of a test that are slow, or that fail and then work.

use std::cell::RefCell;
use std::rc::Rc;
use std::time::Duration;

use crate::net::{self, Error, Request, Response, Result};
use crate::{Headless, Signal, column, effect, fetch, signal, spawn, text};

const TIDE: &str = "https://tide.example/today";

fn say(words: impl Into<String>) -> Response {
    Response {
        status: 200,
        body: words.into().into_bytes(),
        ..Response::default()
    }
}

fn words(answer: Result<Response>) -> String {
    match answer {
        Ok(response) => response.text().unwrap_or_default(),
        Err(error) => error.to_string(),
    }
}

fn app(request: impl Fn() -> Request + 'static) -> Headless {
    let shown = signal("Loading".to_owned());
    Headless::new(300.0, 300.0, 1.0, move || {
        let request = request();
        spawn(async move { shown.set(words(fetch(request).await)) });
        text(shown)
    })
}

#[test]
fn a_slow_server_leaves_the_app_waiting_until_it_answers() {
    net::respond_after(Duration::from_secs(2), |_| Ok(say("low at six")));
    let mut app = app(|| Request::get(TIDE));
    app.advance(1.9);
    assert_eq!(app.read(), ["Loading"]);
    app.advance(0.2);
    assert_eq!(app.read(), ["low at six"]);
}

#[test]
fn any_server_can_be_made_slow() {
    net::delay_answers(Duration::from_secs(2));
    net::respond_with(|_| Ok(say("low at six")));
    let mut app = app(|| Request::get(TIDE));
    app.advance(1.9);
    assert_eq!(app.read(), ["Loading"]);
    app.advance(0.2);
    assert_eq!(app.read(), ["low at six"]);
}

#[test]
fn what_an_app_asked_is_told_once() {
    assert!(!net::has_responder());
    net::respond_with(|request| Ok(say(request.url.clone())));
    assert!(net::has_responder());
    let mut app = app(|| Request::get(TIDE));
    app.settle();
    let asked = net::take_asked();
    assert_eq!(asked, [Request::get(TIDE)]);
    assert_eq!(net::take_asked(), []);
    let answer = net::ask_responder(&asked[0]).expect("a responder");
    assert_eq!(words(answer), TIDE);
    assert_eq!(net::take_asked(), [], "no app asked it");
}

#[test]
fn settling_waits_for_a_slow_server() {
    net::respond_after(Duration::from_secs(2), |_| Ok(say("low at six")));
    let mut app = app(|| Request::get(TIDE));
    app.settle();
    assert_eq!(app.read(), ["low at six"]);
}

#[test]
fn a_request_has_no_more_time_than_its_timeout() {
    net::respond_after(Duration::from_secs(30), |_| Ok(say("low at six")));
    let mut app = app(|| Request::get(TIDE).timeout(Duration::from_secs(5)));
    app.advance(4.9);
    assert_eq!(app.read(), ["Loading"]);
    app.advance(0.2);
    assert_eq!(app.read(), ["the request timed out"]);
}

#[test]
#[should_panic(expected = "still waiting for a server, whose answer `advance` goes on to")]
fn a_server_that_takes_too_long_to_settle_is_told() {
    net::respond_after(Duration::from_secs(30), |_| Ok(say("low at six")));
    app(|| Request::get(TIDE)).settle();
}

#[test]
fn a_request_that_was_given_up_is_not_waited_for() {
    net::respond_after(Duration::from_secs(30), |_| panic!("nobody awaits it"));
    let mut app = Headless::new(300.0, 300.0, 1.0, || {
        spawn(async { drop(fetch(TIDE).await) }).cancel();
        spawn(async {
            let mut fetch = Box::pin(fetch(TIDE));
            let is_sent = std::future::poll_fn(|cx| {
                std::task::Poll::Ready(fetch.as_mut().poll(cx).is_pending())
            });
            assert!(is_sent.await);
        });
        column()
    });
    app.settle();
    app.advance(40.0);
}

#[test]
fn a_server_has_a_request_that_is_given_up_later() {
    let received = signal(Vec::new());
    net::respond_after(Duration::from_secs(1), move |request| {
        received.update(|received| received.push(request.url.clone()));
        Ok(say("low at six"))
    });
    let searched = signal("a");
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        effect(move || {
            let url = format!("{TIDE}?of={}", searched.get());
            spawn(async move { drop(fetch(url).await) });
        });
        column()
    });
    app.advance(0.1);
    searched.set("ab");
    app.settle();
    let expected = ["a", "ab"].map(|place| format!("{TIDE}?of={place}"));
    assert_eq!(received.get(), expected, "the first one was on its way");
}

#[test]
fn the_answer_to_an_earlier_request_may_come_last() {
    let searched = signal(String::from("a"));
    let found: Signal<Vec<String>> = signal(Vec::new());
    let answer = |request: &Request| Ok(say(request.url.replace(TIDE, "for ")));
    net::respond_after(Duration::from_secs(1), answer);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        effect(move || {
            let url = format!("{TIDE}{}", searched.get());
            crate::unowned(|| {
                spawn(async move {
                    let answer = words(fetch(url).await);
                    found.update(|found| found.push(answer));
                })
            });
        });
        column()
    });
    app.advance(0.1);
    net::respond_after(Duration::from_millis(100), answer);
    searched.set("ab".into());
    app.settle();
    assert_eq!(found.get(), ["for ab", "for a"]);
}

fn answers(app_asks: usize) -> Vec<String> {
    let answers = Rc::new(RefCell::new(Vec::new()));
    let told = Rc::clone(&answers);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        spawn(async move {
            for _ in 0..app_asks {
                let answer = words(fetch(TIDE).await);
                told.borrow_mut().push(answer);
            }
        });
        column()
    });
    app.settle();
    answers.take()
}

#[test]
fn a_request_fails_and_the_next_one_works() {
    net::respond_with(|_| Ok(say("low at six")));
    net::respond_once(|_| Err(Error::Unreachable));
    net::respond_once(|_| Err(Error::TimedOut));
    let expected = [
        "the server is unreachable",
        "the request timed out",
        "low at six",
    ];
    assert_eq!(answers(3), expected);
}

#[test]
fn an_answer_for_one_request_leaves_the_others_unreachable() {
    net::respond_once(|request| Ok(say(request.url.clone())));
    assert_eq!(answers(2), [TIDE, "the server is unreachable"]);
}

#[test]
fn an_answer_for_one_request_takes_as_long_as_the_others() {
    net::respond_after(Duration::from_secs(2), |_| Ok(say("low at six")));
    net::respond_once(|_| Err(Error::Unreachable));
    let mut app = app(|| Request::get(TIDE));
    app.advance(1.9);
    assert_eq!(app.read(), ["Loading"]);
    app.settle();
    assert_eq!(app.read(), ["the server is unreachable"]);
}
