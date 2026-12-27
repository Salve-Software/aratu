//! The right to be heard, which all players of an app have together. A system gives it, and takes it for a
//! call or for another app that plays. What is silent needs none.

use std::cell::RefCell;
use std::sync::Arc;
use std::time::Duration;

use aratu_ui::{Headless, Sender, Timer, after_or_at_end, launch_number, listen, unowned};

use crate::playback::Playback;
use crate::{Player, platform, test_phone};

// One thing after the other is played with no moment between them for the music of another app.
const PAUSE_BEFORE_LEAVING: Duration = Duration::from_millis(500);

// A call interrupts, and so does a voice that tells the way. Another app that plays stops this one for
// good, as headphones that are pulled out do. The system forgets all apps if its media server dies.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum News {
    Granted,
    Interrupted,
    MayGoOn,
    Stopped,
    Forgotten,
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

#[derive(Default)]
struct Session {
    launch: u32,
    right: Right,
    heard: Vec<Player>,
    leaving: Option<Timer>,
    news: Option<Sender<News>>,
}

thread_local! {
    static SESSION: RefCell<Session> = RefCell::default();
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
    let known = with_session(|session| session.news.clone());
    let news = known.filter(Sender::is_heard).unwrap_or_else(|| {
        let news = unowned(|| listen(hear));
        with_session(|session| session.news = Some(news.clone()));
        news
    });
    Arc::new(move |told| news.send(told))
}

pub(crate) fn join(player: Player) -> bool {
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
    let tell = teller();
    if Headless::is_running() {
        if test_phone::ask_to_be_heard(tell) {
            with_session(|session| session.right = Right::Granted);
        }
    } else {
        platform::session::ask(tell);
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

fn hear(news: News) {
    let heard = with_session(|session| {
        session.right = match news {
            News::Granted | News::MayGoOn => Right::Granted,
            News::Interrupted => Right::Interrupted,
            News::Stopped => Right::None,
            News::Forgotten => Right::Asked,
        };
        session.heard.clone()
    });
    if news == News::Forgotten {
        return ask();
    }
    for player in heard {
        match news {
            News::Granted => player.change(|playback| playback.let_be_heard(true)),
            News::Interrupted => player.change(Playback::interrupt),
            News::MayGoOn => player.change(Playback::go_on),
            News::Stopped => player.pause(),
            News::Forgotten => {}
        }
    }
}
