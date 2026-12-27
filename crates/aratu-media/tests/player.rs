//! What a player does, in an app that a test drives.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use aratu_media::{Error, MediaSource, Player, PlayerState, load_with, played, playing};
use aratu_ui::{AppState, Headless, column, effect, show, signal, text};

const TALK: &str = "https://tides.example/talk.mp3";
const RAIN: &str = "/sounds/rain.m4a";

fn seconds(seconds: f32) -> Duration {
    Duration::from_secs_f32(seconds)
}

fn open(source: &'static str) -> (Headless, Player) {
    let made = Rc::new(Cell::new(None));
    let given = Rc::clone(&made);
    let app = Headless::new(400.0, 800.0, 1.0, move || {
        let player = Player::new(source);
        given.set(Some(player));
        text(move || format!("At {:.2}", player.position().as_secs_f32()))
    });
    (app, made.get().expect("a player"))
}

fn sources() -> Vec<MediaSource> {
    playing()
        .into_iter()
        .map(|playing| playing.source)
        .collect()
}

#[test]
fn a_player_tells_how_long_it_is_and_how_far() {
    load_with(|source| {
        assert_eq!(*source, MediaSource::from(TALK));
        Ok(seconds(90.0))
    });
    let (mut app, player) = open(TALK);
    app.settle();
    assert_eq!(player.state(), PlayerState::Paused);
    assert_eq!(player.duration(), Some(seconds(90.0)));
    assert_eq!(
        (sources(), played()),
        (vec![], vec![]),
        "nobody pressed play"
    );

    player.play();
    app.advance(5.0);
    assert_eq!(player.state(), PlayerState::Playing);
    assert_eq!(app.read(), ["At 5.00"]);
    assert_eq!(sources(), [TALK.into()]);
    player.pause();
    app.advance(5.0);
    assert_eq!(player.state(), PlayerState::Paused);
    assert_eq!((app.read(), sources()), (vec!["At 5.00".into()], vec![]));
    player.toggle();
    app.advance(2.0);
    assert_eq!(app.read(), ["At 7.00"], "from where it was");
    assert_eq!(played(), [TALK.into()], "it is still the same talk");
}

#[test]
fn the_place_goes_on_by_small_steps() {
    load_with(|_| Ok(seconds(30.0)));
    let (mut app, player) = open(TALK);
    let count = Rc::new(Cell::new(0));
    let counted = Rc::clone(&count);
    effect(move || {
        player.position();
        counted.set(counted.get() + 1);
    });
    player.play();
    app.advance(1.0);
    assert!(
        (20..=30).contains(&count.get()),
        "{} in a second",
        count.get()
    );
}

#[test]
fn a_player_goes_to_a_place_and_no_further_than_its_end() {
    load_with(|_| Ok(seconds(60.0)));
    let (mut app, player) = open(TALK);
    app.settle();
    player.seek(seconds(20.0));
    app.settle();
    assert_eq!(app.read(), ["At 20.00"]);
    player.play();
    app.advance(1.0);
    player.seek_by(15.0);
    app.settle();
    assert_eq!(app.read(), ["At 36.00"]);
    player.seek_by(-50.0);
    app.settle();
    assert_eq!(app.read(), ["At 0.00"]);
    player.pause();
    player.seek(seconds(500.0));
    app.settle();
    assert_eq!(
        (app.read(), player.position()),
        (vec!["At 60.00".into()], seconds(60.0))
    );
}

#[test]
fn a_player_plays_at_another_speed_and_as_loud_as_it_is_told() {
    let (mut app, player) = open(TALK);
    player.set_speed(1.5);
    player.set_volume(0.5);
    player.play();
    app.advance(4.0);
    assert_eq!(app.read(), ["At 6.00"]);
    let [now] = &playing()[..] else {
        panic!("{:?}", playing())
    };
    assert_eq!((now.speed, now.volume), (1.5, 0.5));
    player.set_speed(0.5);
    player.set_volume(7.0);
    app.advance(4.0);
    assert_eq!(app.read(), ["At 8.00"], "also while it plays");
    assert_eq!((player.speed(), player.volume()), (0.5, 1.0));
}

#[test]
fn what_has_ended_begins_again() {
    load_with(|_| Ok(seconds(10.0)));
    let (mut app, player) = open(TALK);
    player.play();
    app.advance(9.9);
    assert_eq!(player.state(), PlayerState::Playing);
    app.advance(0.1);
    assert_eq!(player.state(), PlayerState::Ended);
    assert_eq!(
        (app.read(), player.is_playing()),
        (vec!["At 10.00".into()], false)
    );
    player.play();
    app.advance(2.0);
    assert_eq!(app.read(), ["At 2.00"]);
    assert_eq!(played().len(), 2);
}

#[test]
fn a_loop_has_no_end() {
    load_with(|_| Ok(seconds(10.0)));
    let (mut app, player) = open(RAIN);
    player.set_looping(true);
    player.play();
    app.advance(23.0);
    assert_eq!(player.state(), PlayerState::Playing);
    let place = player.position().as_secs_f32();
    assert!((2.9..=3.1).contains(&place), "{place}");
    player.set_looping(false);
    app.advance(8.0);
    assert_eq!(player.state(), PlayerState::Ended);
}

#[test]
fn why_something_does_not_play_is_told_until_it_does() {
    let is_there = signal(false);
    load_with(move |_| {
        if is_there.get_untracked() {
            Ok(seconds(5.0))
        } else {
            Err(Error::NotFound)
        }
    });
    let (mut app, player) = open(RAIN);
    app.settle();
    assert_eq!(player.state(), PlayerState::Failed(Error::NotFound));
    assert_eq!(player.error(), Some(Error::NotFound));
    player.play();
    app.settle();
    assert_eq!(
        player.error(),
        Some(Error::NotFound),
        "it is still not there"
    );
    is_there.set(true);
    player.play();
    app.settle();
    app.advance(1.0);
    assert_eq!((player.error(), player.is_playing()), (None, true));
    assert_eq!(app.read(), ["At 1.00"]);
}

#[test]
fn a_talk_waits_for_the_network_and_goes_on_with_it() {
    let (mut app, player) = open(TALK);
    player.play();
    app.advance(3.0);
    app.set_online(false);
    app.advance(30.0);
    assert_eq!(player.state(), PlayerState::Waiting);
    assert!(player.is_playing(), "a button would pause it");
    assert_eq!((app.read(), sources()), (vec!["At 3.00".into()], vec![]));
    app.set_online(true);
    app.advance(2.0);
    assert_eq!(player.state(), PlayerState::Playing);
    assert_eq!(app.read(), ["At 5.00"]);
}

#[test]
fn what_is_on_the_phone_needs_no_network() {
    let (mut app, player) = open(RAIN);
    app.set_online(false);
    player.play();
    app.advance(3.0);
    assert_eq!(app.read(), ["At 3.00"]);
}

#[test]
fn what_no_server_sent_loads_with_the_network_and_does_not_begin_by_itself() {
    let mut app = Headless::new(400.0, 800.0, 1.0, column);
    app.set_online(false);
    drop(app);
    let made = Rc::new(Cell::new(None));
    let given = Rc::clone(&made);
    let is_open = signal(false);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let page = move || {
            let player = Player::new(TALK);
            given.set(Some(player));
            column()
        };
        show(is_open, page)
    });
    app.set_online(false);
    is_open.set(true);
    app.settle();
    let player = made.get().expect("a player");
    player.play();
    app.settle();
    assert_eq!(player.error(), Some(Error::Unreachable));
    app.set_online(true);
    app.advance(1.0);
    assert_eq!(player.state(), PlayerState::Paused);
    assert_eq!(played(), [], "minutes later nobody expects a voice");
}

#[test]
fn the_bar_of_a_player_shows_where_it_is_and_takes_it_elsewhere() {
    load_with(|_| Ok(seconds(100.0)));
    let made = Rc::new(Cell::new(None));
    let given = Rc::clone(&made);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let player = Player::new(TALK);
        given.set(Some((player, player.progress())));
        column()
    });
    let (player, bar) = made.get().expect("a player and its bar");
    player.play();
    app.advance(25.0);
    assert_eq!(bar.get(), 0.25);
    for part in [0.4, 0.5, 0.6] {
        bar.set(part);
        app.advance(0.02);
    }
    assert_eq!(player.position(), seconds(60.0), "it follows the finger");
    let heard = playing()[0].position.as_secs_f32();
    assert!(
        (25.0..25.2).contains(&heard),
        "and is not heard at each place: {heard}"
    );
    app.advance(0.2);
    let heard = playing()[0].position.as_secs_f32();
    assert!((60.0..60.2).contains(&heard), "{heard}");
}

#[test]
fn a_player_stops_as_its_app_is_left_and_as_its_screen_closes() {
    let is_open = signal(true);
    let made = Rc::new(Cell::new(None));
    let given = Rc::clone(&made);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let page = move || {
            let player = Player::new(RAIN);
            player.play();
            given.set(Some(player));
            text("Rain")
        };
        show(is_open, page)
    });
    app.settle();
    assert_eq!(sources(), [RAIN.into()], "it begins with the screen");
    app.set_app_state(AppState::Hidden);
    app.set_app_state(AppState::Active);
    assert_eq!(sources(), []);
    let player = made.get().expect("a player");
    player.play();
    app.settle();
    assert_eq!(sources(), [RAIN.into()]);
    is_open.set(false);
    app.settle();
    assert_eq!(sources(), []);
    player.play();
    player.seek_by(1.0);
    app.settle();
    assert_eq!(sources(), [], "nothing is left of it");
}

#[test]
fn one_player_plays_one_thing_after_the_other() {
    let (mut app, player) = open(TALK);
    player.play();
    app.advance(2.0);
    player.load(RAIN);
    app.settle();
    assert_eq!(
        (app.read(), player.is_playing()),
        (vec!["At 0.00".into()], false)
    );
    player.play();
    app.advance(1.0);
    assert_eq!(app.read(), ["At 1.00"]);
    assert_eq!(played(), [TALK.into(), RAIN.into()]);
}

#[test]
fn an_empty_player_waits_for_something_to_play() {
    let made = Rc::new(Cell::new(None));
    let given = Rc::clone(&made);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        given.set(Some(Player::empty()));
        column()
    });
    let player = made.get().expect("a player");
    player.play();
    app.settle();
    assert_eq!(
        (player.state(), player.duration()),
        (PlayerState::Paused, None)
    );
    assert!(!player.is_playing());
    player.load(TALK);
    player.play();
    app.advance(1.0);
    assert_eq!(sources(), [TALK.into()]);
}

#[test]
fn another_phone_has_played_nothing() {
    let (mut app, player) = open(TALK);
    player.play();
    app.settle();
    let _other = Headless::new(400.0, 800.0, 1.0, column);
    assert_eq!((played(), sources()), (vec![], vec![]));
}

#[cfg(debug_assertions)]
#[test]
#[should_panic(expected = "a `Player` was made in a handler, such as that of a tap")]
fn a_tap_makes_no_player_that_nothing_ends() {
    let play = || Player::new(TALK).play();
    Headless::new(100.0, 100.0, 1.0, move || text("Play").on_tap(play)).tap("Play");
}
