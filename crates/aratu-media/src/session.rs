//! The right to be heard, which all players of an app have together. A system gives it, and takes it for a
//! call or for another app that plays. What is silent needs none.

use std::cell::RefCell;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use aratu_system::{SoundNews, tell_players_with};
use aratu_ui::{
    Headless, Sender, Signal, Timer, after_or_at_end, is_played, launch_number, listen_outside,
    signal_per_app, unowned,
};
use serde::{Deserialize, Serialize};

use crate::event::Word;
use crate::playback::Playback;
use crate::{Player, platform, test_phone};

static TELL: Mutex<Option<TellNews>> = Mutex::new(None);

// One thing after the other is played with no moment between them for the music of another app.
const PAUSE_BEFORE_LEAVING: Duration = Duration::from_millis(500);

// A call interrupts, and so does a voice that tells the way. Another app that plays stops this one for
// good, as headphones that are pulled out do. The system forgets all apps if its media server dies.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum News {
    Granted,
    Interrupted,
    MayGoOn,
    Stopped,
    Forgotten,
    MicrophoneOpened,
    MicrophoneClosed,
}

pub(crate) type TellNews = Arc<dyn Fn(News) + Send + Sync>;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Right {
    #[default]
    None,
    Asked,
    Granted,
    Interrupted,
}

#[derive(Clone, Default)]
enum Listener {
    #[default]
    None,
    OfTheTape,
    OfTheSystem(Sender<News>),
}

#[derive(Default)]
struct Session {
    launch: u32,
    right: Right,
    is_recording: bool,
    heard: Vec<Player>,
    leaving: Option<Timer>,
    listeners: Arc<Mutex<Vec<Sender<News>>>>,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::default();
    static LISTENER: Signal<Listener> = signal_per_app(Listener::default);
}

fn with_session<R>(f: impl FnOnce(&mut Session) -> R) -> R {
    SESSION.with_borrow_mut(|session| {
        let launch = launch_number();
        if session.launch != launch {
            *session = Session {
                launch,
                ..Session::default()
            };
        }
        f(session)
    })
}

fn teller() -> TellNews {
    let listeners = with_session(|session| Arc::clone(&session.listeners));
    Arc::new(move |news| {
        let mut listeners = listeners.lock().unwrap_or_else(PoisonError::into_inner);
        listeners.retain(Sender::is_heard);
        if let Some(listener) = listeners.first() {
            listener.send(news);
        }
    })
}

fn listen_in_this_app() {
    let own = LISTENER.with(|listener| listener.get_untracked());
    let is_there = match own {
        Listener::None => false,
        Listener::OfTheTape => is_played(),
        Listener::OfTheSystem(own) => own.is_heard(),
    };
    if is_there {
        return;
    }
    let listener = unowned(|| listen_outside("the right to be heard", hear));
    let own = listener
        .clone()
        .map_or(Listener::OfTheTape, Listener::OfTheSystem);
    LISTENER.with(|listener| listener.update(|listener| *listener = own));
    let Some(listener) = listener else {
        return;
    };
    let listeners = with_session(|session| Arc::clone(&session.listeners));
    let mut listeners = listeners.lock().unwrap_or_else(PoisonError::into_inner);
    listeners.push(listener);
}

pub(crate) fn join(player: Player) -> bool {
    listen_in_this_app();
    let is_new = with_session(|session| {
        if let Some(leaving) = session.leaving.take() {
            leaving.cancel();
        }
        if !session.heard.contains(&player) {
            session.heard.push(player);
        }
        let has_to_ask = matches!(session.right, Right::None | Right::Interrupted);
        if has_to_ask {
            session.right = Right::Asked;
        }
        has_to_ask
    });
    if is_new {
        ask();
    }
    with_session(|session| session.right == Right::Granted)
}

fn ask() {
    tell_players_with(hear_of_phone);
    let tell = teller();
    if Headless::is_asked() {
        if test_phone::ask_to_be_heard(tell) {
            with_session(|session| session.right = Right::Granted);
        }
    } else if !is_played() {
        *TELL.lock().unwrap_or_else(PoisonError::into_inner) = Some(tell);
        platform::session::ask();
    }
}

pub(crate) fn tell(news: News) {
    let tell = TELL.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(tell) = tell {
        tell(news);
    }
}

fn hear_of_phone(news: SoundNews) {
    let news = match news {
        SoundNews::CallBegan => News::Interrupted,
        SoundNews::CallEnded => News::MayGoOn,
        SoundNews::MicrophoneOpened => News::MicrophoneOpened,
        SoundNews::MicrophoneClosed => News::MicrophoneClosed,
    };
    if Headless::is_asked() {
        test_phone::tell(news);
    } else {
        tell(news);
    }
}

pub(crate) fn leave(player: Player) {
    let is_last = with_session(|session| {
        session.heard.retain(|heard| *heard != player);
        session.heard.is_empty() && session.right != Right::None
    });
    if is_last {
        let timer = after_or_at_end(PAUSE_BEFORE_LEAVING, leave_if_silent);
        let before = with_session(|session| session.leaving.replace(timer));
        if let Some(before) = before {
            before.cancel();
        }
    }
}

fn leave_if_silent() {
    let is_silent = with_session(|session| {
        session.leaving = None;
        let is_silent = session.heard.is_empty();
        if is_silent {
            session.right = Right::None;
        }
        is_silent
    });
    if !is_silent {
        return;
    }
    if Headless::is_running() {
        test_phone::leave_session();
    } else {
        platform::session::leave();
    }
}

pub(crate) fn is_interrupted() -> bool {
    with_session(|session| session.right == Right::Interrupted)
}

impl Session {
    fn news_for_players(&mut self, news: News) -> Option<News> {
        self.right = match news {
            News::MicrophoneOpened => {
                self.is_recording = true;
                return Some(News::Interrupted);
            }
            News::MicrophoneClosed => {
                self.is_recording = false;
                return (self.right == Right::Granted).then_some(News::MayGoOn);
            }
            News::Interrupted | News::MayGoOn if self.right == Right::None => return None,
            News::Granted | News::MayGoOn => Right::Granted,
            News::Interrupted => Right::Interrupted,
            News::Stopped => Right::None,
            News::Forgotten => Right::Asked,
        };
        let is_too_early = self.is_recording && news == News::MayGoOn;
        (!is_too_early).then_some(news)
    }
}

fn hear(news: News) {
    let (news, heard) =
        with_session(|session| (session.news_for_players(news), session.heard.clone()));
    let Some(news) = news else { return };
    if news == News::Forgotten {
        return ask();
    }
    for words in heard.into_iter().filter_map(Player::words) {
        words.send(Word::News(news));
    }
}

pub(crate) fn follow(player: Player, news: News) {
    match news {
        News::Granted => player.change(|playback| playback.let_be_heard(true)),
        News::Interrupted => player.change(Playback::interrupt),
        News::MayGoOn => player.change(Playback::go_on),
        News::Stopped => player.pause(),
        News::Forgotten | News::MicrophoneOpened | News::MicrophoneClosed => {}
    }
}
