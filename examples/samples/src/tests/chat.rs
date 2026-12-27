use std::cell::RefCell;
use std::rc::Rc;

use aratu::net::{Error, Message, Method, Response, WebSocket, accept_sockets_with, respond_with};
use aratu::prelude::*;

use super::{in_light_and_dark, open, run_one, save};

type Sockets = Rc<RefCell<Vec<WebSocket>>>;

fn message(id: usize, from: &str, text: &str) -> String {
    let at = format!("2026-01-15T08:{id:02}:00Z");
    format!(r#"{{"id": "{id}", "from": "{from}", "text": "{text}", "at": "{at}"}}"#)
}

// Answers with these messages, and keeps the server's end of each socket.
fn answer_with(messages: &[String]) -> Sockets {
    let body = format!("[{}]", messages.join(","));
    respond_with(move |request| {
        let is_sent = request.method == Method::Post;
        Ok(Response {
            status: 200,
            body: if is_sent {
                Vec::new()
            } else {
                body.clone().into()
            },
            ..Response::default()
        })
    });
    let sockets = Sockets::default();
    let kept = Rc::clone(&sockets);
    accept_sockets_with(move |_, socket| {
        kept.borrow_mut().push(socket);
        Ok(())
    });
    sockets
}

pub(super) fn answer() -> Sockets {
    let told = [
        "Fenders are out",
        "The wind turns to the south",
        "Coffee is on",
    ];
    let told = told.iter().enumerate();
    answer_with(
        &told
            .map(|(at, text)| message(at, "Ana", text))
            .collect::<Vec<_>>(),
    )
}

fn answer_with_many() -> Sockets {
    let told = (0..40).map(|at| message(at, "Ana", &format!("Line {at}.")));
    answer_with(&told.collect::<Vec<_>>())
}

fn say(sockets: &Sockets, id: usize, text: &str) {
    let sockets = sockets.borrow();
    let socket = sockets.last().expect("a socket");
    socket.send(Message::Text(message(id, "Cy", text)));
}

fn write(app: &mut Headless, text: &str) {
    app.tap("Message");
    app.type_text(text);
    app.tap("Send");
}

#[test]
fn the_newest_message_is_in_sight_as_it_opens() {
    let _sockets = answer_with_many();
    let mut app = open("Chat");
    app.settle();
    assert!(app.find("Line 39.").is_some() && app.find("Line 0.").is_none());
}

#[test]
fn a_message_is_there_at_once_and_tells_when_it_was_heard() {
    let _sockets = answer();
    let mut app = open("Chat");
    app.settle();
    write(&mut app, "Coming");
    assert!(app.find("Coming").is_some() && app.find("On its way").is_some());
    app.settle();
    assert!(app.find("On its way").is_none() && app.find("10:00").is_some());
}

#[test]
fn a_message_that_was_not_heard_can_be_sent_again() {
    let _sockets = answer();
    let mut app = open("Chat");
    app.settle();
    respond_with(|_| Err(Error::Unreachable));
    write(&mut app, "Coming");
    app.settle();
    app.relaunch(|| run_one("Chat"));
    app.settle();
    assert!(app.find("Coming").is_some(), "it is on the disk");

    let _sockets = answer();
    app.tap("Not sent. Try again");
    app.settle();
    assert!(app.find("Not sent").is_none() && app.find("Coming").is_some());
}

#[test]
fn what_comes_moves_nothing_for_who_reads_further_up() {
    let sockets = answer_with_many();
    let mut app = open("Chat");
    app.settle();
    app.scroll_to("Line 20.");
    app.settle();
    let read = app.find("Line 20.").expect("a message").frame;
    say(&sockets, 50, "Land in sight");
    app.settle();
    assert_eq!(app.find("Line 20.").expect("the same").frame, read);

    app.tap("1 new");
    app.settle();
    assert!(app.find("Land in sight").is_some() && app.find("1 new").is_none());
}

#[test]
fn a_socket_that_ends_is_opened_again() {
    let sockets = answer();
    let mut app = open("Chat");
    app.settle();
    let first = sockets.borrow_mut().pop().expect("a socket");
    first.close();
    app.advance(4.0);
    app.settle();
    say(&sockets, 50, "Land in sight");
    app.settle();
    assert!(app.find("Land in sight").is_some());
}

#[test]
fn without_a_network_it_shows_what_is_on_the_disk() {
    let _sockets = answer();
    let mut app = open("Chat");
    app.settle();
    respond_with(|_| Err(Error::Unreachable));
    accept_sockets_with(|_, _| Err(Error::Unreachable));
    app.relaunch(|| run_one("Chat"));
    app.settle();
    assert!(app.find("No network").is_some() && app.find("Coffee is on").is_some());
}

#[test]
fn pictures() {
    let _sockets = answer();
    in_light_and_dark("Chat", |app, look| {
        app.settle();
        write(
            app,
            "I bring the big thermos, and something to eat for all of us.",
        );
        app.settle();
        save(app, &format!("chat-{look}"));
    });
}
