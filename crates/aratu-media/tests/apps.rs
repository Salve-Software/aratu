//! Players in two apps of one thread, as the screens that another app shows. One phone plays for both.

use std::cell::Cell;
use std::rc::Rc;

use aratu_media::{
    MediaButton, Player, PlayerState, begin_call, end_call, now_playing, playing, press,
};
use aratu_shell::driver::Driver;
use aratu_shell::{App, Appearance, Input, Insets, View, Waker};
use aratu_ui::{Config, Headless, column, open_app, row, run};

const VIEW: View = View {
    width: 400.0,
    height: 800.0,
    scale: 1.0,
    safe_area: Insets::all(0.0),
    bottom_bar: 0.0,
    appearance: Appearance::Light,
    text_scale: 1.0,
    drawn_ahead: [0.0; 2],
};

struct Screen<A> {
    app: Driver<A>,
    player: Player,
}

fn open(source: &'static str) -> Screen<impl App> {
    let made = Rc::new(Cell::new(None));
    let given = Rc::clone(&made);
    let root = move || {
        let player = Player::new(source);
        player.set_now_playing(source);
        given.set(Some(player));
        row()
    };
    let waker = Waker::new(|| ());
    let opened = open_app(|| run(Config::default(), root), waker.clone());
    let (_, app) = opened.expect("an app");
    let mut app = Driver::new(app, VIEW, waker);
    app.input(Input::Woken);
    app.set_current(false);
    let player = made.get().expect("a player");
    Screen { app, player }
}

impl<A: App> Screen<A> {
    fn turn(&mut self, act: impl FnOnce(Player)) {
        self.app.set_current(true);
        act(self.player);
        for _ in 0..3 {
            self.app.input(Input::Woken);
        }
        self.app.set_current(false);
    }

    fn state(&mut self) -> PlayerState {
        self.turn(|_| ());
        self.player.state()
    }

    fn close(mut self) {
        self.app.set_current(true);
        self.app.end();
    }
}

fn count_playing() -> usize {
    playing().len()
}

#[test]
fn a_call_reaches_the_screen_that_plays_after_the_first_one_closed() {
    let _phone = Headless::new(400.0, 800.0, 1.0, column);
    let [mut list, mut episode] = [open("/rain.m4a"), open("/talk.mp3")];
    list.turn(Player::play);
    episode.turn(Player::play);
    list.turn(|_| ());
    assert_eq!(count_playing(), 2);

    begin_call();
    list.turn(|_| ());
    assert_eq!(list.state(), PlayerState::Paused);
    assert_eq!(episode.state(), PlayerState::Paused);
    end_call();
    list.turn(|_| ());
    assert_eq!(episode.state(), PlayerState::Playing);

    list.close();
    assert_eq!(count_playing(), 1);
    begin_call();
    assert_eq!(episode.state(), PlayerState::Paused);
    end_call();
    assert_eq!(episode.state(), PlayerState::Playing);
}

#[test]
fn a_button_of_the_lock_screen_is_for_the_screen_that_it_shows() {
    let _phone = Headless::new(400.0, 800.0, 1.0, column);
    let [mut list, mut episode] = [open("/rain.m4a"), open("/talk.mp3")];
    episode.turn(Player::play);
    list.turn(Player::play);
    list.turn(Player::pause);
    episode.turn(|player| player.seek_by(10.0));
    list.close();
    assert!(now_playing().is_some());
    press(MediaButton::Pause);
    assert_eq!(episode.state(), PlayerState::Paused);
}
