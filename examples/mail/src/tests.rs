mod session;

use std::time::Instant;

use aratu::{Headless, Role, Stack};

use super::*;

fn open() -> (Screens, Headless) {
    let screens = Stack::new(Screen::Inbox);
    let root = move || app(screens, signal(0.0));
    (screens, Headless::new(400.0, 860.0, 3.0, root))
}

#[test]
fn a_message_that_was_opened_is_read() {
    let (screens, mut app) = open();
    assert_eq!(app.read()[..2], ["Inbox", "1000 unread"]);

    app.tap("Dinner on Saturday");
    app.settle();
    assert_eq!(screens.depth(), 2);
    assert!(app.find("the engine stays out of the water").is_some());
    assert!(app.find("unread").is_none(), "the inbox is covered");

    app.tap("Back");
    app.settle();
    assert_eq!(app.read()[..2], ["Inbox", "999 unread"]);
}

#[test]
fn a_reply_is_written_and_sent() {
    let (screens, mut app) = open();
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
    assert_eq!(screens.depth(), 2);
    assert!(app.find("Reply").is_some());
}

#[test]
fn the_text_of_a_message_can_be_selected_but_not_edited() {
    let (_, mut app) = open();
    app.tap("Dinner on Saturday");
    app.settle();
    let paragraph = "the engine stays out of the water";
    assert_eq!(app.find(paragraph).map(|read| read.role), Some(Role::Text));

    app.hold(paragraph);
    let word = app.selected().expect("a selection");
    assert!(!word.is_empty() && !word.contains(' '), "{word:?}");
    app.type_text("x");
    assert_eq!(app.selected(), Some(word));
    assert!(app.find(paragraph).is_some());
}

#[test]
fn the_text_of_a_quote_can_be_selected_but_not_edited() {
    let (_, mut app) = open();
    app.tap("Dinner on Saturday");
    app.settle();
    app.tap("Reply");
    app.settle();
    assert!(app.find(" wrote:").is_some());

    app.hold("the engine stays out of the water");
    assert!(app.selected().is_some_and(|word| !word.is_empty()));
    app.type_text("x");
    let reply = app.find("Your answer").map(|field| field.value);
    assert_eq!(reply, Some(String::new()), "the field is not focused");
}

#[test]
fn a_long_press_toggles_whether_a_message_is_read() {
    let (screens, mut app) = open();
    app.hold("Tide table");
    assert_eq!((screens.depth(), app.read()[1].as_str()), (1, "999 unread"));
    app.hold("Tide table");
    assert_eq!(app.read()[1], "1000 unread");
}

#[test]
fn going_back_from_the_inbox_leaves_the_app() {
    let (screens, mut app) = open();
    app.tap("Invoice 2047");
    app.settle();
    assert!(app.go_back());
    app.settle();
    assert_eq!(screens.depth(), 1);
    assert!(!app.go_back());
}

#[test]
fn a_row_far_down_the_list_opens_its_own_message() {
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
    let (screens, mut app) = open();
    for index in 0..12 {
        let start = Instant::now();
        screens.push(Screen::Message(index));
        app.advance(1e-6);
        let shown = start.elapsed();
        app.settle();
        screens.pop();
        app.settle();
        println!("message {index}: first frame after {shown:?}");
    }
}

#[test]
fn nothing_is_wrong_on_any_phone() {
    aratu::explorer::explore(|| run(Arguments::from_script(None)));
}
