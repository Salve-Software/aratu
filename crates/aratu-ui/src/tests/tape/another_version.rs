//! Sessions of an app that are played with another version of it, and those that go back in time.

#[cfg(target_vendor = "apple")]
use serde_json::json;

use aratu_shell::AccessAction;

use super::*;
use crate::headless::live::tape_reader;
use crate::{Config, scroll};

fn a_visit() -> Vec<u8> {
    let field = tap(200, 60.0, 60.0);
    let name = letters(260, "Salt");
    let enter = (
        Duration::from_millis(300),
        Input::Key {
            key: crate::Key::Enter,
            modifiers: crate::Modifiers::default(),
        },
    );
    let remove_bread = tap(420, 280.0, 140.0);
    let done = tap(60, 20.0, 20.0)
        .into_iter()
        .chain(field)
        .chain([name, enter]);
    used(shop_app, done.chain(remove_bread), 600)
}

#[test]
fn a_session_is_played_as_it_was() {
    let tape = a_visit();
    let replay = played(&tape, shop_app);
    assert_eq!(replay.difference(), None);
    let names = ["Milk", "Tea", "Item 3", "Salt"];
    for name in names {
        assert!(replay.find(name).is_some(), "{name}: {:?}", replay.read());
    }
    assert!(replay.find("Bread").is_none());
}

fn next_version() -> Result<(), Error> {
    run(Config::default(), || {
        let header = text("What to buy this week, and nothing else").font_size(30.0);
        let list = shop(&["Bread", "Milk", "Tea"]);
        column()
            .fill()
            .padding(20.0)
            .child(header)
            .child(list.flex(1.0))
    })
}

#[test]
fn a_touch_finds_its_element_in_another_version_of_the_app() {
    let tape = a_visit();
    let replay = played(&tape, next_version);
    let first = replay.difference().expect("another screen");
    assert!(first.at < Duration::from_millis(50), "{first:?}");
    let read = replay.read();
    for name in ["Milk", "Tea", "Item 3", "Salt"] {
        assert!(read.iter().any(|text| text == name), "{name}: {read:?}");
    }
    assert!(!read.iter().any(|text| text == "Bread"), "{read:?}");
}

#[test]
fn a_screen_reader_finds_its_element_in_another_version_of_the_app() {
    let written = AccessAction::SetText("Salt".into());
    let acts = [
        ("Add", AccessAction::Activate),
        ("Name", written),
        ("Remove", AccessAction::Activate),
    ];
    let tape = tape_reader([300.0, 400.0], acts, shop_app).tape;
    let mut replay = Replay::of(&tape, next_version).expect("a tape");
    let story = replay.story();
    let read = replay.read();
    assert!(read.contains(&"Item 3".to_owned()), "{read:?}");
    assert_eq!(replay.find("Name").expect("the field").value, "Salt");
    let whats: Vec<&str> = story.iter().map(|event| event.what.as_str()).collect();
    assert!(whats[1].starts_with("a screen reader presses the text \"Add\" (crates/"));
    assert!(whats[2].starts_with("a screen reader writes in the field \"Name\" (crates/"));
    assert_eq!(story[3].went.len(), 1, "one was removed: {:?}", story[3]);
}

#[test]
#[should_panic(expected = "a finger touched the text \"Add\"")]
fn a_touch_that_finds_nothing_is_told() {
    let tape = a_visit();
    let other = || {
        run(Config::default(), || {
            let names = ["Milk", "Bread"].map(|name| text(name).height(40.0));
            column().fill().padding(4.0).child(scroll().children(names))
        })
    };
    played(&tape, other);
}

#[test]
fn a_session_goes_forward_and_back() {
    let tape = a_visit();
    let mut replay = Replay::of(&tape, shop_app).expect("a tape");
    let mut time_of = |name: &str| {
        while !replay.read().contains(&name.to_owned()) {
            assert!(replay.step(), "{name:?} comes in the session");
        }
        replay.time()
    };
    let (item, salt) = (time_of("Item 3"), time_of("Salt"));
    let times = [Duration::ZERO, item, salt, replay.length()];
    let mut look = |time| {
        replay.go_to(time);
        (replay.read(), replay.picture().pixels().to_vec())
    };
    let first = times.map(&mut look);
    assert!(!first[0].0.contains(&"Item 3".to_owned()));
    assert!(first[1].0.contains(&"Item 3".to_owned()));
    assert!(first[2].0.contains(&"Salt".to_owned()));
    assert!(!first[3].0.contains(&"Bread".to_owned()));
    for (at, time) in times.into_iter().enumerate().rev() {
        assert!(look(time) == first[at], "at {time:?}");
    }
}

#[test]
#[cfg(target_vendor = "apple")]
fn each_session_has_the_letters_of_its_own_phone() {
    let own = a_visit();
    let end = own.iter().position(|byte| *byte == b'\n').expect("a line");
    let arial = "/System/Library/Fonts/Supplemental/Arial.ttf";
    let line = json!({ "aratu_session": 1, "letters": [arial, arial], "system": "android" });
    let other = [line.to_string().as_bytes(), &own[end..]].concat();
    assert!(played(&other, shop_app).difference().is_some());
    assert_eq!(played(&own, shop_app).difference(), None);
}

#[test]
fn letters_that_are_not_beside_the_file_are_told() {
    let own = a_visit();
    let end = own.iter().position(|byte| *byte == b'\n').expect("a line");
    let line =
        r#"{"aratu_session":1,"letters":["letters/A.ttf","letters/B.ttf"],"system":"android"}"#;
    let sent = [line.as_bytes(), &own[end..]].concat();
    let why = |tape: &[u8]| {
        let replay = played(tape, next_version);
        replay.difference().expect("another screen").why.clone()
    };
    assert!(why(&sent).contains("the letters of its phone are not beside"));
    assert_eq!(why(&own), "the screen shows something else");
}

#[test]
fn what_is_no_session_is_told() {
    let error = |tape: &[u8]| Replay::of(tape, shop_app).err().unwrap_or_default();
    assert!(error(b"").contains("no session"));
    assert!(error(b"{\"a\":1}\n").contains("no session"));
    assert!(error(b"{\"aratu_session\":9}\n").contains("format 9"));
    assert!(error(b"{\"aratu_session\":1}\n").contains("ended before"));
}
