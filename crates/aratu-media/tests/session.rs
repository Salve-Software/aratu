//! What is heard of an app, beside calls and what other apps play.

use std::cell::Cell;
use std::rc::Rc;

use aratu_media::{
    MediaSource, Player, PlayerState, begin_call, end_call, playing, pull_headphones,
};
use aratu_system::{Microphone, set_microphone};
use aratu_ui::{Headless, row};

const TALK: &str = "https://tides.example/talk.mp3";
const RAIN: &str = "/sounds/rain.m4a";

fn open<const N: usize>(sources: [&'static str; N]) -> (Headless, [Player; N]) {
    let made = Rc::new(Cell::new(None));
    let given = Rc::clone(&made);
    let app = Headless::new(400.0, 800.0, 1.0, move || {
        given.set(Some(sources.map(Player::new)));
        row()
    });
    (app, made.get().expect("the players"))
}

fn heard() -> Vec<MediaSource> {
    let playing = playing().into_iter();
    let heard = playing.filter(|playing| playing.volume > 0.0);
    heard.map(|playing| playing.source).collect()
}

#[test]
fn a_call_stops_what_is_heard_and_lets_it_go_on() {
    let (mut app, [talk, rain]) = open([TALK, RAIN]);
    talk.play();
    app.advance(5.0);
    begin_call();
    app.advance(60.0);
    assert_eq!(heard(), []);
    assert_eq!(talk.state(), PlayerState::Paused);
    assert!(!talk.is_playing(), "the button plays it");
    end_call();
    app.advance(2.0);
    assert_eq!(heard(), [TALK.into()], "the rain was not told to play");
    assert_eq!(talk.position().as_secs_f32().round(), 7.0);
    assert_eq!(rain.state(), PlayerState::Paused);
}

#[test]
fn what_the_user_paused_during_a_call_stays_as_it_is() {
    let (mut app, [talk]) = open([TALK]);
    talk.play();
    app.advance(1.0);
    begin_call();
    app.settle();
    talk.pause();
    app.settle();
    end_call();
    app.advance(2.0);
    assert_eq!((heard(), talk.state()), (vec![], PlayerState::Paused));
}

#[test]
fn what_is_played_during_a_call_is_heard_after_it() {
    let (mut app, [talk, rain]) = open([TALK, RAIN]);
    talk.play();
    app.advance(1.0);
    begin_call();
    app.settle();
    rain.play();
    app.advance(1.0);
    assert_eq!(heard(), []);
    end_call();
    app.settle();
    assert_eq!(heard(), [TALK.into(), RAIN.into()]);
}

#[test]
fn nothing_is_heard_while_the_app_records_but_what_the_user_plays_then() {
    let (mut app, [talk, rain]) = open([TALK, RAIN]);
    talk.play();
    app.advance(1.0);
    set_microphone(Microphone::Open);
    app.advance(5.0);
    assert_eq!(heard(), []);
    rain.play();
    app.settle();
    assert_eq!(heard(), [RAIN.into()]);
    set_microphone(Microphone::Closed);
    app.settle();
    assert_eq!(heard(), [TALK.into(), RAIN.into()]);
}

#[test]
fn what_stands_still_for_a_call_and_the_microphone_waits_for_both() {
    let (mut app, [talk]) = open([TALK]);
    talk.play();
    app.advance(1.0);
    for is_call_first in [true, false] {
        set_microphone(Microphone::Open);
        begin_call();
        app.settle();
        assert_eq!(heard(), []);
        if is_call_first {
            end_call();
        } else {
            set_microphone(Microphone::Closed);
        }
        app.settle();
        assert_eq!(heard(), [], "one of the two is still there");
        end_call();
        set_microphone(Microphone::Closed);
        app.settle();
        assert_eq!(heard(), [TALK.into()]);
    }
}

#[test]
fn headphones_that_are_pulled_out_stop_it_for_good() {
    let (mut app, [talk]) = open([TALK]);
    talk.play();
    app.advance(3.0);
    pull_headphones();
    app.advance(60.0);
    assert_eq!((heard(), talk.state()), (vec![], PlayerState::Paused));
    assert_eq!(talk.position().as_secs_f32().round(), 3.0);
    talk.play();
    app.advance(1.0);
    assert_eq!(
        heard(),
        [TALK.into()],
        "out of the phone, if the user wants"
    );
}

#[test]
fn what_is_silent_goes_on_during_a_call() {
    let (mut app, [film]) = open(["https://tides.example/surf.mp4"]);
    film.set_volume(0.0);
    film.play();
    app.advance(1.0);
    begin_call();
    app.advance(1.0);
    assert_eq!(film.state(), PlayerState::Playing);
    film.set_volume(1.0);
    app.settle();
    assert_eq!(heard(), [], "it has a sound now, and a call goes on");
    end_call();
    app.settle();
    assert_eq!(heard().len(), 1);
}
