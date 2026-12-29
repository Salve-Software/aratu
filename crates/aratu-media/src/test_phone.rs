//! The players of a test. Their time goes on with `advance`, and nobody hears them.

use std::cell::RefCell;
use std::path::Path;
use std::rc::Rc;
use std::time::{Duration, Instant};

use aratu_ui::{Timer, after, is_online, launch_number, now, on_test_phone, unowned, untrack};

use crate::MediaSource;
use crate::controls::{MediaButton, NowPlaying, TellPress};
use crate::event::{Error, Event, Loaded, Tell, Told};
use crate::session::{News, TellNews};
use crate::source::extension_of;

const USUAL_LENGTH: Duration = Duration::from_mins(1);
const FILM_SIZE: [f32; 2] = [1920.0, 1080.0];
const FILMS: [&str; 5] = ["mp4", "m4v", "mov", "webm", "m3u8"];
// A clock that a test moves is off by some nanoseconds, and what is to happen after five seconds has to.
const EARLY: Duration = Duration::from_millis(1);

type Loader = Rc<dyn Fn(&MediaSource) -> Result<Duration, Error>>;

thread_local! {
    static LOADER: RefCell<Option<Loader>> = const { RefCell::new(None) };
}

/// Something that a headless app plays at the moment, and how.
#[derive(Clone, Debug, PartialEq)]
pub struct Playing {
    pub source: MediaSource,
    pub position: Duration,
    pub speed: f32,
    pub volume: f32,
}

/// Answers for what the players of a headless app load, for tests: returns how long it is, or why it does
/// not play. Without it everything is a minute long.
pub fn load_with(answer: impl Fn(&MediaSource) -> Result<Duration, Error> + 'static) {
    LOADER.set(Some(Rc::new(answer)));
}

/// Returns what a headless app plays at the moment, for tests. What waits for the network is not there.
pub fn playing() -> Vec<Playing> {
    on_test_phone(|phone: &mut Phone| phone.playing())
}

/// Returns what a headless app has played so far, in the order in which each began, for tests.
pub fn played() -> Vec<MediaSource> {
    on_test_phone(|phone: &mut Phone| phone.played.clone())
}

/// Begins a call on the phone of a headless app, for tests: what is heard of the app stops for it.
pub fn begin_call() {
    on_test_phone(|phone: &mut Phone| {
        phone.is_in_call = true;
        phone.tell(News::Interrupted);
    });
}

/// Ends the call of a headless app, for tests: what stopped for it goes on.
pub fn end_call() {
    on_test_phone(|phone: &mut Phone| {
        phone.is_in_call = false;
        phone.tell(News::MayGoOn);
    });
}

/// Pulls out the headphones of a headless app, for tests, or begins the music of another app. Either stops
/// what is heard of this one.
pub fn pull_headphones() {
    on_test_phone(|phone: &mut Phone| phone.tell(News::Stopped));
}

/// Returns what the lock screen shows of a headless app, for tests.
pub fn now_playing() -> Option<NowPlaying> {
    on_test_phone(|phone: &mut Phone| Some(phone.outside.as_ref()?.0.clone()))
}

/// Presses a button on the lock screen or on the headphones of a headless app, for tests.
pub fn press(button: MediaButton) {
    on_test_phone(|phone: &mut Phone| {
        if let Some((_, tell)) = &phone.outside {
            tell(button);
        }
    });
}

#[derive(Default)]
struct Phone {
    players: Vec<TestPlayer>,
    played: Vec<MediaSource>,
    last_number: u32,
    is_in_call: bool,
    session: Option<TellNews>,
    outside: Option<(NowPlaying, TellPress)>,
}

struct TestPlayer {
    number: u32,
    launch: u32,
    tell: Tell,
    load: u32,
    source: Option<MediaSource>,
    length: Duration,
    position: Duration,
    going_since: Option<Instant>,
    is_told_to_play: bool,
    is_noted: bool,
    speed: f32,
    volume: f32,
    is_looping: bool,
    end: Option<Timer>,
}

impl Phone {
    fn tell(&self, news: News) {
        if let Some(tell) = &self.session {
            tell(news);
        }
    }

    fn playing(&self) -> Vec<Playing> {
        let players = self
            .players
            .iter()
            .filter(|player| player.going_since.is_some() && player.launch == launch_number());
        let playing = players.filter_map(|player| {
            Some(Playing {
                source: player.source.clone()?,
                position: player.position_now(),
                speed: player.speed,
                volume: player.volume,
            })
        });
        playing.collect()
    }
}

impl TestPlayer {
    fn tell(&self, event: Event) {
        (self.tell)(Told {
            load: self.load,
            event,
        });
    }

    fn position_now(&self) -> Duration {
        let gone = self.going_since.map_or(Duration::ZERO, |since| {
            now().saturating_duration_since(since)
        });
        (self.position + gone.mul_f32(self.speed)).min(self.length)
    }

    fn halt(&mut self) {
        self.position = self.position_now();
        self.going_since = None;
        if let Some(end) = self.end.take() {
            end.cancel();
        }
    }

    fn needs_network(&self) -> bool {
        matches!(self.source, Some(MediaSource::Url(_)))
    }

    fn go(&mut self) -> Option<MediaSource> {
        self.halt();
        self.going_since = Some(now());
        let left = self.length.saturating_sub(self.position);
        let left = left.div_f32(self.speed).saturating_sub(EARLY);
        let number = self.number;
        self.end = Some(unowned(|| after(left, move || end(number))));
        let is_new = !std::mem::replace(&mut self.is_noted, true);
        self.source.clone().filter(|_| is_new)
    }

    fn go_or_wait(&mut self, is_online: bool) -> Option<MediaSource> {
        if !is_online && self.needs_network() {
            self.halt();
            self.tell(Event::Waiting);
            return None;
        }
        self.tell(Event::Started);
        if self.source.as_ref().is_some_and(is_film) {
            self.tell(Event::FilmShown);
        }
        self.go()
    }
}

fn with_player<R: Default>(number: u32, f: impl FnOnce(&mut TestPlayer) -> R) -> R {
    on_test_phone(|phone: &mut Phone| {
        let mut players = phone.players.iter_mut();
        let player = players.find(|player| player.number == number);
        player.map(f).unwrap_or_default()
    })
}

pub(crate) fn ask_to_be_heard(tell: TellNews) -> bool {
    on_test_phone(|phone: &mut Phone| {
        phone.session = Some(tell);
        if phone.is_in_call {
            phone.tell(News::Interrupted);
        }
        !phone.is_in_call
    })
}

pub(crate) fn show_outside(what: &NowPlaying, tell: TellPress) {
    on_test_phone(|phone: &mut Phone| phone.outside = Some((what.clone(), tell)));
}

pub(crate) fn hide_outside() {
    on_test_phone(|phone: &mut Phone| phone.outside = None);
}

pub(crate) fn leave_session() {
    on_test_phone(|phone: &mut Phone| phone.session = None);
}

pub(crate) fn note_played(played: Option<MediaSource>) {
    if let Some(source) = played {
        on_test_phone(|phone: &mut Phone| phone.played.push(source));
    }
}

fn end(number: u32) {
    let again = with_player(number, |player| {
        player.halt();
        player.is_noted = false;
        if player.is_looping {
            player.position = Duration::ZERO;
            return player.go();
        }
        player.position = player.length;
        player.is_told_to_play = false;
        player.tell(Event::Ended);
        None
    });
    note_played(again);
}

pub(crate) fn add_player(tell: Tell) -> u32 {
    on_test_phone(|phone: &mut Phone| {
        phone.last_number += 1;
        phone.players.push(TestPlayer {
            number: phone.last_number,
            launch: launch_number(),
            tell,
            load: 0,
            source: None,
            length: Duration::ZERO,
            position: Duration::ZERO,
            going_since: None,
            is_told_to_play: false,
            is_noted: false,
            speed: 1.0,
            volume: 1.0,
            is_looping: false,
            end: None,
        });
        phone.last_number
    })
}

pub(crate) fn remove_player(number: u32) {
    on_test_phone(|phone: &mut Phone| phone.players.retain(|player| player.number != number));
}

pub(crate) fn unload(number: u32) {
    with_player(number, |player| {
        player.halt();
        player.source = None;
        player.is_told_to_play = false;
    });
}

pub(crate) fn open(number: u32, load: u32, source: &MediaSource) {
    let is_unreachable = matches!(source, MediaSource::Url(_)) && !untrack(is_online);
    let loader = LOADER.with_borrow(Clone::clone);
    let answer = match loader {
        _ if is_unreachable => Err(Error::Unreachable),
        Some(answer) => answer(source),
        None => Ok(USUAL_LENGTH),
    };
    with_player(number, |player| {
        player.load = load;
        player.source = Some(source.clone());
        player.position = Duration::ZERO;
        player.is_noted = false;
        player.length = answer.clone().unwrap_or_default();
        player.tell(match answer {
            Ok(length) => Event::Ready(Loaded {
                duration: Some(length),
                film_size: is_film(source).then_some(FILM_SIZE),
            }),
            Err(error) => Event::Failed(error),
        });
    });
}

fn is_film(source: &MediaSource) -> bool {
    let of_path = |path: &Path| {
        let extension = path.extension().unwrap_or_default();
        FILMS
            .iter()
            .any(|film| extension.eq_ignore_ascii_case(film))
    };
    match source {
        MediaSource::Url(url) => of_path(Path::new(url.split(['?', '#']).next().unwrap_or(url))),
        MediaSource::File(path) => of_path(path),
        MediaSource::Static(bytes) => FILMS.contains(&extension_of(bytes)),
        MediaSource::Bytes(bytes) => FILMS.contains(&extension_of(bytes)),
    }
}

pub(crate) fn play(number: u32, speed: f32) {
    let is_online = untrack(is_online);
    let played = with_player(number, |player| {
        player.halt();
        player.speed = speed;
        player.is_told_to_play = true;
        player.go_or_wait(is_online)
    });
    note_played(played);
}

pub(crate) fn pause(number: u32) {
    with_player(number, |player| {
        player.halt();
        player.is_told_to_play = false;
    });
}

pub(crate) fn seek(number: u32, to: Duration) {
    with_player(number, |player| {
        let goes_on = player.going_since.is_some();
        player.halt();
        player.position = to.min(player.length);
        if goes_on {
            player.go();
        }
        player.tell(Event::Sought);
    });
}

pub(crate) fn set_volume(number: u32, volume: f32) {
    with_player(number, |player| player.volume = volume);
}

pub(crate) fn set_looping(number: u32, is_looping: bool) {
    with_player(number, |player| player.is_looping = is_looping);
}

pub(crate) fn position(number: u32) -> Option<Duration> {
    with_player(number, |player| Some(player.position_now()))
}

pub(crate) fn hear_of_network(number: u32, is_online: bool) {
    let played = with_player(number, |player| {
        let is_told = player.is_told_to_play && player.needs_network();
        if is_told && player.going_since.is_some() != is_online {
            player.go_or_wait(is_online)
        } else {
            None
        }
    });
    note_played(played);
}
