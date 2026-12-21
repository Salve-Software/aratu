use std::time::Instant;

use aratu_ui::{Headless, Stack};

use super::*;

fn open() -> (Nav, Headless) {
    let nav = Stack::new(Screen::Inbox);
    (
        nav,
        Headless::new(400.0, 860.0, 3.0, move || app(nav, signal(0.0))),
    )
}

#[test]
fn a_message_opens_and_closes_as_read() {
    let (nav, mut app) = open();
    assert_eq!(app.read()[..2], ["Inbox", "1000 unread"]);

    app.tap("Dinner on Saturday");
    app.settle();
    assert_eq!(nav.depth(), 2);
    assert!(app.find("the engine stays out of the water").is_some());
    assert!(app.find("unread").is_none(), "the inbox is covered");

    app.tap("Inbox");
    app.settle();
    assert_eq!(app.read()[..2], ["Inbox", "999 unread"]);
}

#[test]
fn an_answer_is_written_over_its_message() {
    let (nav, mut app) = open();
    app.tap("Notes from Tuesday");
    app.settle();
    app.tap("Reply");
    app.settle();
    assert!(app.find("To Felipe Souza").is_some());

    app.tap("Your answer");
    app.type_text("See you there");
    assert_eq!(
        app.find("Your answer").map(|field| field.value),
        Some("See you there".into())
    );

    app.tap("Send");
    app.settle();
    assert_eq!(nav.depth(), 2);
    assert!(app.find("Reply").is_some());
}

#[test]
fn a_message_is_selected_to_be_copied_and_takes_no_writing() {
    let (_, mut app) = open();
    app.tap("Dinner on Saturday");
    app.settle();
    let paragraph = "the engine stays out of the water";
    assert_eq!(app.find(paragraph).map(|read| read.role), Some(Role::Text));

    app.hold(paragraph);
    let word = app.selected().expect("the paragraph has the focus");
    assert!(!word.is_empty() && !word.contains(' '), "{word:?}");
    app.type_text("x");
    assert_eq!(app.selected(), Some(word));
    assert!(app.find(paragraph).is_some());
}

#[test]
fn the_message_answered_is_quoted_to_be_copied_from() {
    let (_, mut app) = open();
    app.tap("Dinner on Saturday");
    app.settle();
    app.tap("Reply");
    app.settle();
    assert!(app.find(" wrote:").is_some());

    app.hold("the engine stays out of the water");
    assert!(app.selected().is_some_and(|word| !word.is_empty()));
    app.type_text("x");
    let answer = app.find("Your answer").map(|field| field.value);
    assert_eq!(answer, Some(String::new()), "the answer lost the focus");
}

#[test]
fn a_long_press_marks_a_message_without_opening_it() {
    let (nav, mut app) = open();
    app.hold("Tide table");
    assert_eq!((nav.depth(), app.read()[1].as_str()), (1, "999 unread"));
    app.hold("Tide table");
    assert_eq!(app.read()[1], "1000 unread");
}

#[test]
fn going_back_leaves_only_from_the_inbox() {
    let (nav, mut app) = open();
    app.tap("Invoice 2047");
    app.settle();
    assert!(app.go_back());
    app.settle();
    assert_eq!(nav.depth(), 1);
    assert!(!app.go_back());
}

#[test]
fn a_message_far_down_opens_the_one_it_shows() {
    let (_, mut app) = open();
    for _ in 0..5 {
        app.drag([200.0, 700.0], [200.0, 200.0], 0.08);
        app.settle();
    }
    let rows = app.elements();
    let row = rows.iter().find(|row| row.frame[1] > 300.0).expect("a row");
    let sender = row.label.split(", ").nth(1).expect("after the initials");
    app.tap(&row.label);
    app.settle();
    assert!(
        app.find(sender).is_some(),
        "{sender} among {:?}",
        app.read()
    );
}

#[test]
#[ignore = "prints timings: cargo test --release -p mail time_ -- --ignored --nocapture"]
fn time_opening_messages() {
    let (nav, mut app) = open();
    for index in 0..12 {
        let start = Instant::now();
        nav.push(Screen::Message(index));
        app.advance(1e-6);
        let shown = start.elapsed();
        app.settle();
        nav.pop();
        app.settle();
        println!("message {index}: first frame after {shown:?}");
    }
}
