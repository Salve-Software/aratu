use std::time::Duration;

use aratu::media::{MediaButton, NowPlaying, playing, press};
use aratu::prelude::*;

use super::{in_light_and_dark, open, save};

fn place() -> Duration {
    playing().first().expect("it plays").position
}

#[test]
fn the_buttons_play_it_and_go_on_or_back() {
    let mut app = open("Episode");
    app.tap("Play");
    app.advance(20.0);
    assert!(app.find("0:20").is_some());
    app.tap("Forward 15 seconds");
    app.tap("Back 15 seconds");
    app.tap("Back 15 seconds");
    app.settle();
    assert_eq!(place().as_secs(), 5);
    app.tap("Pause");
    app.settle();
    assert!(playing().is_empty());
}

#[test]
fn it_goes_on_while_nobody_sees_the_app() {
    let mut app = open("Episode");
    app.tap("Play");
    app.set_app_state(AppState::Hidden);
    app.advance(10.0);
    assert_eq!(place().as_secs(), 10);
    let shown = aratu::media::now_playing();
    assert_eq!(
        shown,
        Some(NowPlaying::new("Low tide").artist("Harbor Radio"))
    );
    press(MediaButton::Pause);
    app.settle();
    assert!(playing().is_empty());
}

#[test]
fn a_faster_speed_is_heard_at_once() {
    let mut app = open("Episode");
    app.tap("Play");
    app.tap("2×");
    app.advance(5.0);
    assert_eq!(playing()[0].speed, 2.0);
}

#[test]
fn pictures() {
    in_light_and_dark("Episode", |app, look| {
        app.tap("Play");
        app.advance(20.0);
        save(app, &format!("episode-{look}"));
    });
}
