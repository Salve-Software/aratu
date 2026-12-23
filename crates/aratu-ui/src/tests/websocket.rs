use std::cell::RefCell;
use std::rc::Rc;

use crate::net::{self, Error, Message, WebSocket};
use crate::{Headless, Signal, column, show, signal, spawn};

const URL: &str = "wss://tide.example/live";

fn app(is_shown: Signal<bool>, run: impl AsyncFn(WebSocket) + Clone + 'static) -> Headless {
    let connected = move || {
        let run = run.clone();
        spawn(async move {
            let socket = WebSocket::connect(URL).await.expect("a server");
            run(socket).await;
        });
        column()
    };
    Headless::new(300.0, 300.0, 1.0, move || {
        column().child(show(move || is_shown.get(), connected.clone()))
    })
}

type Log = Rc<RefCell<Vec<String>>>;

fn echo_and_log() -> Log {
    let log = Log::default();
    let written = Rc::clone(&log);
    net::accept_sockets_with(move |request, client| {
        assert_eq!(request.url, URL);
        let log = Rc::clone(&written);
        spawn(async move {
            while let Ok(Some(Message::Text(text))) = client.receive().await {
                log.borrow_mut().push(text.clone());
                client.send(text.to_uppercase());
            }
            log.borrow_mut().push("closed".into());
        });
        Ok(())
    });
    log
}

#[test]
fn messages_reach_the_server_and_come_back_in_order() {
    let log = echo_and_log();
    let answers = signal(Vec::new());
    let mut app = app(signal(true), async move |socket| {
        socket.send("low");
        socket.send("high");
        while let Ok(Some(Message::Text(answer))) = socket.receive().await {
            answers.update(|answers| answers.push(answer));
        }
    });
    app.settle();
    assert_eq!(*log.borrow(), ["low", "high"]);
    assert_eq!(answers.get(), ["LOW", "HIGH"]);
}

#[test]
fn a_socket_closes_with_the_element_that_opened_it() {
    let log = echo_and_log();
    let is_shown = signal(true);
    let mut app = app(
        is_shown,
        async |socket| {
            while let Ok(Some(_)) = socket.receive().await {}
        },
    );
    app.settle();
    assert_eq!(*log.borrow(), [""; 0]);

    is_shown.set(false);
    app.settle();
    assert_eq!(*log.borrow(), ["closed"]);
}

#[test]
fn what_arrived_before_a_socket_closed_can_still_be_read() {
    net::accept_sockets_with(|_, client| {
        client.send("low");
        client.send("high");
        Ok(())
    });
    let received = signal(Vec::new());
    let mut app = app(signal(true), async move |socket| {
        socket.close();
        socket.send("lost");
        while let Ok(Some(message)) = socket.receive().await {
            received.update(|received| received.push(message));
        }
        received.update(|received| received.push("the end".into()));
    });
    app.settle();
    let expected = ["low", "high", "the end"].map(Message::from);
    assert_eq!(received.get(), expected);
}

#[test]
fn a_socket_the_server_refuses_is_an_error() {
    net::accept_sockets_with(|_, _| Err(Error::TimedOut));
    let result = signal(None);
    let mut app = Headless::new(300.0, 300.0, 1.0, move || {
        spawn(async move {
            let connected = WebSocket::connect(URL).await;
            result.set(Some(connected.map(|_| ()).unwrap_err()));
        });
        column()
    });
    app.settle();
    assert_eq!(result.get(), Some(Error::TimedOut));
}
