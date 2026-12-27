//! A phone that loses its network, and gets it back.

use std::time::Duration;

use crate::net::{self, Error, Message, Response, WebSocket};
use crate::{
    Config, Headless, ImageSource, ImageState, Signal, column, fetch, image, is_online, run, show,
    signal, spawn, text,
};

const TIDE: &str = "https://tide.example/today";

fn low_at_six() -> Response {
    Response {
        status: 200,
        body: b"low at six".to_vec(),
        ..Response::default()
    }
}

fn ask(shown: Signal<String>) {
    spawn(async move {
        let answer = fetch(TIDE).await;
        shown.set(match answer {
            Ok(response) => response.text().unwrap_or_default(),
            Err(error) => error.to_string(),
        });
    });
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
