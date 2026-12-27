use aratu::{Headless, Key, Modifiers};

use super::{Arguments, Conversation, run, screen};

fn open(count: u64) -> (Headless, Conversation) {
    let conversation = Conversation::new(count);
    let mut app = Headless::new(400.0, 800.0, 2.0, move || screen(conversation));
    app.settle();
    (app, conversation)
}

fn words(conversation: Conversation, from_the_end: usize) -> String {
    let words = |messages: &Vec<super::Message>| {
        let at = messages.len() - 1 - from_the_end;
        messages[at].words.clone()
    };
    conversation.messages.with(words)
}

fn bottom_of(app: &Headless, words: &str) -> f32 {
    let elements = app.elements();
    let mut lines = elements.iter().rev();
    let line = lines.find(|line| line.label == words).expect("in sight");
    line.frame[1] + line.frame[3]
}

#[test]
fn it_opens_at_the_last_message() {
    let (app, conversation) = open(2_000);
    let last = words(conversation, 0);
    let composer = app.find("Message").expect("the field").frame[1];
    let bottom = bottom_of(&app, &last);
    assert!(
        bottom < composer && bottom > composer - 40.0,
        "{bottom} of {composer}"
    );
}

#[test]
fn what_is_sent_and_its_answer_come_at_the_bottom() {
    let (mut app, conversation) = open(3);
    app.tap("Message");
    app.type_text("A new one");
    app.tap("Send");
    app.settle();
    let first = bottom_of(&app, "A new one");
    assert_eq!(words(conversation, 0), "A new one");

    app.advance(1.0);
    app.settle();
    assert!(app.find("typing…").is_some());
    assert!(bottom_of(&app, "A new one") < first - 30.0);
    app.advance(3.0);
    app.settle();
    assert!(app.find("online").is_some());
    assert_eq!(conversation.messages.with(Vec::len), 5);
    assert!((bottom_of(&app, &words(conversation, 0)) - first).abs() < 1.0);
}

#[test]
fn older_messages_come_as_the_first_ones_are_reached_and_move_nothing() {
    let (mut app, conversation) = open(500);
    for _ in 0..12 {
        app.drag([200.0, 150.0], [200.0, 600.0], 0.4);
    }
    let known = conversation.messages.with(Vec::len);
    assert!(known > 80, "{known} messages");
    app.settle();
    let before = app.read();
    app.advance(1.0);
    assert_eq!(app.read(), before);
}

#[test]
fn a_message_is_deleted_by_holding_it() {
    let (mut app, conversation) = open(1);
    let words = words(conversation, 0);
    app.hold(&words);
    app.settle();
    assert_eq!(app.read(), ["Marina", "online", "Emoji", "Message", "Send"]);
}

#[test]
fn an_emoji_goes_where_the_caret_is_and_the_writing_goes_on() {
    let (mut app, conversation) = open(1);
    app.tap("Message");
    app.type_text("Hello Marina");
    for _ in 0.." Marina".len() {
        app.press_key(Key::Left, Modifiers::default());
    }
    assert!(app.is_keyboard_shown());
    app.tap("Emoji");
    app.tap("🎉");
    app.type_text("!");
    assert!(!app.is_keyboard_shown());
    app.tap("Keyboard");
    assert!(app.find("🎉").is_none(), "the bar is closed");
    assert!(app.is_keyboard_shown());
    app.tap("Send");
    assert_eq!(words(conversation, 0), "Hello🎉! Marina");
}

#[test]
fn a_button_goes_back_to_the_last_message() {
    let (mut app, conversation) = open(500);
    assert!(app.find("Last message").is_none());
    app.drag([200.0, 200.0], [200.0, 600.0], 0.4);
    app.settle();
    app.tap("Last message");
    app.settle();
    assert!(app.find("Last message").is_none());
    let composer = app.find("Message").expect("the field").frame[1];
    let bottom = bottom_of(&app, &words(conversation, 0));
    assert!(bottom < composer && bottom > composer - 40.0);
}

#[test]
fn nothing_is_wrong_on_any_phone() {
    aratu::explorer::explore(|| run(Arguments::from_script(None)));
}
