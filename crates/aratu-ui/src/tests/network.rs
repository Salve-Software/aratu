//! A phone that loses its network, and gets it back.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use crate::net::{self, Error, Message, Method, Request, Response, WebSocket};
use crate::{
    Config, Element, Headless, ImageSource, ImageState, Signal, column, effect, fetch, image,
    is_online, run, show, signal, spawn, text,
};

const TIDE: &str = "https://tide.example/today";
const PHOTO: &[u8] = include_bytes!("../../../aratu-image/tests/fixtures/interlaced.png");

fn answer(status: u16, body: &[u8]) -> Response {
    Response {
        status,
        body: body.to_vec(),
        ..Response::default()
    }
}

fn low_at_six() -> Response {
    answer(200, b"low at six")
}

fn words(answer: net::Result<Response>) -> String {
    match answer {
        Ok(response) => response.text().unwrap_or_default(),
        Err(error) => error.to_string(),
    }
}

fn ask(shown: Signal<String>) {
    spawn(async move { shown.set(words(fetch(TIDE).await)) });
}

fn tide() -> Result<(), crate::Error> {
    run(Config::default(), || {
        let shown = signal(String::from("Tides"));
        column()
            .child(show(|| !is_online(), || text("Offline")))
            .child(text(shown).padding(60.0).on_tap(move || ask(shown)))
    })
}

#[test]
fn a_screen_tells_that_there_is_no_network_until_it_is_back() {
    let mut app = Headless::launch(tide);
    assert_eq!(app.read(), ["Tides"]);
    app.set_online(false);
    assert_eq!(app.read(), ["Offline", "Tides"]);
    app.set_online(true);
    assert_eq!(app.read(), ["Tides"]);
}

#[test]
fn an_app_can_be_opened_with_no_network() {
    let mut app = Headless::launch(tide);
    app.set_online(false);
    app.relaunch(tide);
    assert!(app.find("Offline").is_some());
    app.restart(tide);
    assert!(app.find("Offline").is_some());
    let another_phone = Headless::launch(tide);
    assert!(another_phone.find("Offline").is_none());
}

#[test]
fn a_request_with_no_network_does_not_reach_the_server() {
    net::respond_with(|_| Ok(low_at_six()));
    let mut app = Headless::launch(tide);
    app.set_online(false);
    app.tap("Tides");
    app.settle();
    assert!(app.find("the server is unreachable").is_some());
    assert_eq!(net::take_asked(), []);
    app.set_online(true);
    app.tap("the server is unreachable");
    app.settle();
    assert!(app.find("low at six").is_some());
}

#[test]
fn an_answer_that_is_on_its_way_is_lost_with_the_network() {
    net::respond_after(Duration::from_secs(2), |_| Ok(low_at_six()));
    let mut app = Headless::launch(tide);
    app.tap("Tides");
    app.advance(1.0);
    app.set_online(false);
    app.advance(0.1);
    assert!(app.find("the connection was lost").is_some());
    app.set_online(true);
    app.settle();
    assert!(app.find("low at six").is_none(), "it does not come later");
}

#[test]
fn an_image_fails_with_no_network() {
    let state = signal(ImageState::Loading);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        let photo = ImageSource::url("https://tide.example/1.png");
        image(photo).size(50.0, 50.0).image_state(state)
    });
    app.set_online(false);
    app.settle();
    assert_eq!(state.get(), ImageState::Failed);
}

#[test]
fn an_image_that_got_no_answer_loads_once_the_network_is_back() {
    let asked = Rc::new(Cell::new(0));
    let count = Rc::clone(&asked);
    let [lost, missing] = [(); 2].map(|()| signal(ImageState::Loading));
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        net::respond_with(move |request| {
            count.set(count.get() + 1);
            let is_there = request.url.ends_with("1.png");
            Ok(answer(if is_there { 200 } else { 404 }, PHOTO))
        });
        let photo = |name: &str, state| {
            let photo = ImageSource::url(format!("https://tide.example/{name}.png"));
            image(photo).size(50.0, 50.0).image_state(state)
        };
        column().child(photo("1", lost)).child(photo("2", missing))
    });
    app.set_online(false);
    app.settle();
    let states = || [lost.get(), missing.get()];
    assert_eq!(states(), [ImageState::Failed; 2]);
    app.set_online(true);
    app.settle();
    assert_eq!(states(), [ImageState::Shown, ImageState::Failed]);
    let before = asked.get();
    app.set_online(false);
    app.set_online(true);
    app.settle();
    assert_eq!(
        asked.get(),
        before,
        "a server that has no such image was asked"
    );
}

#[test]
fn an_image_lost_as_the_network_changed_is_asked_for_over_the_new_one() {
    let state = signal(ImageState::Loading);
    let failed = signal(false);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        net::respond_with(|_| Ok(answer(200, PHOTO)));
        effect(move || {
            if state.get() == ImageState::Failed {
                failed.set(true);
            }
        });
        let photo = ImageSource::url("https://tide.example/1.png");
        image(photo).size(50.0, 50.0).image_state(state)
    });
    app.set_online(false);
    app.set_online(true);
    app.settle();
    assert_eq!(state.get(), ImageState::Shown);
    assert!(!failed.get(), "nobody has to hear of it");
}

#[test]
fn a_socket_ends_with_the_network_and_no_other_opens() {
    net::accept_sockets_with(|_, socket| {
        spawn(async move {
            socket.send("low at six");
            let end = socket.receive().await;
            assert!(end.is_err(), "the server is told too");
        });
        Ok(())
    });
    let heard = signal(Vec::new());
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        spawn(async move {
            let socket = WebSocket::connect("wss://tide.example").await;
            let socket = socket.expect("a server");
            while let Ok(Some(message)) = socket.receive().await {
                heard.update(|heard| heard.push(Ok(message)));
            }
            let again = WebSocket::connect("wss://tide.example").await;
            heard.update(|heard| heard.extend(again.err().map(Err)));
        });
        column()
    });
    app.settle();
    assert_eq!(heard.get(), [Ok(Message::from("low at six"))]);
    app.set_online(false);
    app.settle();
    assert_eq!(heard.get().last(), Some(&Err(Error::Unreachable)));
}

fn upload(shown: Signal<String>) -> Element {
    let send = move || {
        spawn(async move {
            shown.set("Sending".into());
            let request = Request::post(TIDE, "low at six");
            shown.set(words(fetch(request).wait_for_network().await));
        });
    };
    text(shown).padding(60.0).on_tap(send)
}

fn uploading() -> Headless {
    let mut app = Headless::launch(|| run(Config::default(), || upload(signal("Send".into()))));
    app.set_online(false);
    app.tap("Send");
    app.settle();
    app
}

#[test]
fn a_request_that_waits_for_the_network_is_sent_once_it_is_back() {
    net::respond_with(|_| Ok(low_at_six()));
    let mut app = uploading();
    app.advance(3_600.0);
    assert_eq!(app.read(), ["Sending"]);
    assert_eq!(net::take_asked(), []);
    app.set_online(true);
    app.settle();
    assert_eq!(app.read(), ["low at six"]);
    assert_eq!(net::take_asked(), [Request::post(TIDE, "low at six")]);
}

#[test]
fn a_network_that_is_not_ready_at_once_gets_more_tries() {
    net::respond_with(|_| Ok(low_at_six()));
    let mut app = uploading();
    net::respond_once(|_| Err(Error::Unreachable));
    app.set_online(true);
    app.settle();
    assert_eq!(app.read(), ["low at six"]);
}

#[test]
fn a_server_that_is_gone_is_told_also_to_a_request_that_waits() {
    net::respond_with(|_| Err(Error::Unreachable));
    let shown = signal("Send".into());
    let mut app = Headless::launch(move || run(Config::default(), move || upload(shown)));
    app.tap("Send");
    app.advance(1.5);
    assert_eq!(app.read(), ["Sending"]);
    app.settle();
    assert_eq!(app.read(), ["the server is unreachable"]);
    assert_eq!(net::take_asked().len(), 3);
}

#[test]
fn an_answer_that_is_an_error_ends_a_request_that_waits() {
    net::respond_with(|_| Err(Error::Untrusted));
    let mut app = uploading();
    app.set_online(true);
    app.settle();
    assert_eq!(app.read(), ["the connection is not secure"]);
    assert_eq!(net::take_asked().len(), 1);
}

#[test]
fn what_was_lost_on_its_way_is_asked_for_again_but_not_done_twice() {
    net::respond_after(Duration::from_secs(2), |_| Ok(low_at_six()));
    for (method, expected) in [
        (Method::Get, "low at six"),
        (Method::Put, "low at six"),
        (Method::Post, "the request failed: the connection was lost"),
    ] {
        let shown = signal(String::from("Sending"));
        let mut app = Headless::new(300.0, 300.0, 1.0, move || {
            let request = Request::new(method, TIDE);
            spawn(async move { shown.set(words(fetch(request).wait_for_network().await)) });
            text(shown)
        });
        app.advance(1.0);
        app.set_online(false);
        app.advance(60.0);
        app.set_online(true);
        app.settle();
        assert_eq!(app.read(), [expected], "{method:?}");
    }
}

#[test]
fn a_screen_that_was_left_sends_nothing_later() {
    net::respond_with(|_| Ok(low_at_six()));
    let is_open = signal(true);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        show(is_open, || {
            spawn(async { drop(fetch(TIDE).wait_for_network().await) });
            text("A screen")
        })
    });
    app.set_online(false);
    app.settle();
    is_open.set(false);
    app.settle();
    app.set_online(true);
    app.settle();
    assert_eq!(net::take_asked(), []);
}

#[test]
fn a_download_and_a_stream_wait_for_the_network_too() {
    net::respond_with(|_| Ok(low_at_six()));
    let heard = signal(Vec::new());
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        spawn(async move {
            let file = Headless::directory();
            std::fs::create_dir_all(&file).expect("the disk of the phone");
            let file = file.join("tide.txt");
            let saved = fetch(TIDE).wait_for_network().save_to(&file).await;
            assert!(saved.is_ok_and(|response| response.is_ok()));
            let text = std::fs::read_to_string(file).expect("the file");
            heard.update(|heard| heard.push(text));
        });
        spawn(async move {
            let stream = fetch(TIDE).wait_for_network().stream().await;
            let line = stream.expect("a server").line().await;
            heard.update(|heard| heard.extend(line.expect("a body")));
        });
        column()
    });
    app.set_online(false);
    app.settle();
    assert_eq!(heard.get(), [""; 0]);
    app.set_online(true);
    app.settle();
    assert_eq!(heard.get(), ["low at six"; 2]);
}
