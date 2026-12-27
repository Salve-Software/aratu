//! What a phone shows of a player outside of the app, and what its buttons do.

use std::cell::Cell;
use std::rc::Rc;
use std::time::Duration;

use aratu_media::{MediaButton, NowPlaying, Player, now_playing, playing, press};
use aratu_ui::{AppState, Headless, row, show, signal};

const TIDES: [&str; 3] = [
    "https://tides.example/low.mp3",
    "https://tides.example/rising.mp3",
    "https://tides.example/high.mp3",
];

fn open() -> (Headless, Player) {
    let made = Rc::new(Cell::new(None));
    let given = Rc::clone(&made);
    let app = Headless::new(400.0, 800.0, 1.0, move || {
        given.set(Some(Player::new(TIDES[0])));
        row()
    });
    (app, made.get().expect("a player"))
}

fn position(player: Player) -> f32 {
    player.position().as_secs_f32().round()
}

#[test]
fn a_player_goes_on_out_of_sight_if_the_lock_screen_shows_it() {
    for is_shown in [false, true] {
        let (mut app, player) = open();
        if is_shown {
            player.set_now_playing(NowPlaying::new("Low tide").artist("The Bay"));
        }
        player.play();
        app.advance(5.0);
        app.set_app_state(AppState::Hidden);
        app.advance(5.0);
        assert_eq!(playing().len(), usize::from(is_shown));
        let shown = is_shown.then(|| NowPlaying::new("Low tide").artist("The Bay"));
        assert_eq!(now_playing(), shown);
    }
}

#[test]
fn the_lock_screen_shows_only_what_was_played() {
    let (mut app, player) = open();
    player.set_now_playing("Low tide");
    app.settle();
    assert_eq!(now_playing(), None);
    player.play();
    app.settle();
    assert_eq!(now_playing(), Some("Low tide".into()));
    player.pause();
    app.settle();
    assert_eq!(now_playing(), Some("Low tide".into()), "to play it again");
}

#[test]
fn buttons_outside_do_what_those_of_the_app_do() {
    let (mut app, player) = open();
    player.set_now_playing("Low tide");
    player.play();
    app.advance(20.0);
    app.set_app_state(AppState::Hidden);
    let mut after = |button| {
        press(button);
        app.settle();
        (player.is_playing(), position(player))
    };
    assert_eq!(after(MediaButton::Pause), (false, 20.0));
    assert_eq!(after(MediaButton::Play), (true, 20.0));
    assert_eq!(after(MediaButton::Toggle), (false, 20.0));
    assert_eq!(after(MediaButton::Forward), (false, 35.0));
    assert_eq!(after(MediaButton::Back), (false, 20.0));
    let there = MediaButton::SeekTo(Duration::from_secs(48));
    assert_eq!(after(there), (false, 48.0));
}

#[test]
fn the_next_one_of_a_list_is_played_out_of_sight() {
    let (mut app, player) = open();
    let at = signal(0);
    let go = move |by: usize| {
        at.update(|at| *at = (*at + by) % TIDES.len());
        player.load(TIDES[at.get_untracked()]);
        player.set_now_playing(format!("Tide {}", at.get_untracked()));
        player.play();
    };
    player.on_next(move || go(1));
    player.on_previous(move || go(2));
    go(0);
    app.set_app_state(AppState::Hidden);
    let mut after = |button| {
        press(button);
        app.advance(1.0);
        let sources: Vec<_> = playing().into_iter().map(|it| it.source).collect();
        (sources, now_playing())
    };
    let expected = |at: usize| (vec![TIDES[at].into()], Some(format!("Tide {at}").into()));
    assert_eq!(after(MediaButton::Next), expected(1));
    assert_eq!(after(MediaButton::Next), expected(2));
    assert_eq!(after(MediaButton::Previous), expected(1));
}

#[test]
fn a_player_that_is_gone_is_not_shown_anymore() {
    let is_open = signal(true);
    let mut app = Headless::new(400.0, 800.0, 1.0, move || {
        let screen = || {
            let player = Player::new(TIDES[0]);
            player.set_now_playing("Low tide");
            player.play();
            row()
        };
        show(move || is_open.get(), screen)
    });
    app.advance(1.0);
    assert!(now_playing().is_some());
    is_open.set(false);
    app.settle();
    assert_eq!((now_playing(), playing()), (None, vec![]));
}
