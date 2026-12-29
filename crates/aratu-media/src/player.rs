//! The player of an app: signals over what a system plays.

mod film;
mod network;
mod outside;
mod ticks;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::time::Duration;

use aratu_system::cache_directory;
use aratu_ui::{
    AppState, Headless, Scope, Sender, Signal, Timer, after, app_state, background, batch, binding,
    effect, is_online, listen_outside, on_cleanup, owner, scope, signal, spawn, unowned, untrack,
};

use crate::engine::Engine;
use crate::event::{Error, Event, Loaded, Told, Word};
use crate::playback::{Playback, PlayerState, Settings, Shown};
use crate::source::{Place, write_once};
use crate::{MediaSource, controls, session, test_phone};
use network::Tries;
use outside::Outside;
use ticks::Ticks;

const SLOWEST: f32 = 0.25;
const FASTEST: f32 = 4.0;
// A row that is flung past is gone before, and asks for nothing.
const PAUSE_BEFORE_LOADING: Duration = Duration::from_millis(200);
const PAUSE_AFTER_AIMING: Duration = Duration::from_millis(100);
// The system stops a player for a call, and tells of the call at about the same time.
const PAUSE_FOR_A_REASON: Duration = Duration::from_secs(1);

/// Plays an address, a file, or bytes that are in the app. It ends with the screen or the scope that made
/// it, and what it returns is reactive.
#[derive(Clone, Copy)]
pub struct Player {
    state: Signal<PlayerState>,
    is_playing: Signal<bool>,
    position: Signal<Duration>,
    loaded: Signal<Loaded>,
    settings: Signal<Settings>,
    has_begun: Signal<bool>,
    shows_film: Signal<bool>,
    awaits_network: Signal<bool>,
    inner: Signal<Rc<Inner>>,
}

struct Inner {
    playback: RefCell<Playback>,
    words: Option<Sender<Word>>,
    scope: Scope,
    ticks: Ticks,
    tries: Tries,
    opening: Cell<Option<Timer>>,
    aiming: Cell<Option<Timer>>,
    elements: Cell<usize>,
    viewers: Cell<usize>,
    is_heard: Cell<bool>,
    outside: Outside,
}

impl PartialEq for Player {
    fn eq(&self, other: &Self) -> bool {
        self.inner == other.inner
    }
}

impl Inner {
    fn end(&self) {
        let timers = [&self.opening, &self.aiming];
        for timer in timers.into_iter().filter_map(Cell::take) {
            timer.cancel();
        }
        self.ticks.stop();
        self.tries.stop();
        self.playback.borrow_mut().engine.close();
    }
}

impl Player {
    /// Creates a player of something, which it loads: it is ready to play then, and knows how long that
    /// is. Make it while the screen is described, and not in a handler.
    #[track_caller]
    pub fn new(source: impl Into<MediaSource>) -> Self {
        let player = Self::empty();
        player.load(source);
        player
    }

    /// Creates a player with nothing to play yet: for one that the whole app has, above its `stack`, and
    /// that gets one thing after the other with `load`.
    #[track_caller]
    pub fn empty() -> Self {
        debug_assert!(
            owner().is_some(),
            "a `Player` was made in a handler, such as that of a tap, where nothing would end it. Make \
             it while the screen is described, and give it in the handler what to play: \
             `player.load(…)` and `player.play()`"
        );
        let hears: Rc<Cell<Option<Self>>> = Rc::default();
        let of_player = Rc::clone(&hears);
        let words = listen_outside("player", move |word| {
            if let Some(player) = of_player.get() {
                player.hear(word);
            }
        });
        let teller = words.clone();
        let engine = Engine::new(Arc::new(move |told| {
            if let Some(words) = &teller {
                words.send(Word::Told(told));
            }
        }));
        let playback = Playback::new(engine);
        let Shown {
            state,
            position,
            loaded,
            settings,
            ..
        } = playback.shown();
        let inner = Rc::new(Inner {
            playback: RefCell::new(playback),
            words,
            scope: scope(|| ()).0,
            ticks: Ticks::default(),
            tries: Tries::default(),
            opening: Cell::default(),
            aiming: Cell::default(),
            elements: Cell::default(),
            viewers: Cell::default(),
            is_heard: Cell::default(),
            outside: Outside::default(),
        });
        let player = Self {
            state: signal(state),
            is_playing: signal(false),
            position: signal(position),
            loaded: signal(loaded),
            settings: signal(settings),
            has_begun: signal(false),
            shows_film: signal(false),
            awaits_network: signal(false),
            inner: signal(Rc::clone(&inner)),
        };
        on_cleanup(move || {
            inner.end();
            session::leave(player);
            controls::leave(player);
        });
        hears.set(Some(player));
        player.follow_app();
        player
    }

    fn follow_app(self) {
        effect(move || {
            if app_state() == AppState::Hidden && !self.goes_on_out_of_sight() {
                untrack(|| self.pause());
            }
        });
        self.follow_network();
        if Headless::is_asked() {
            let number = self.with_playback(|playback| playback.engine.test_number());
            effect(move || test_phone::hear_of_network(number.unwrap_or_default(), is_online()));
        }
    }

    /// Loads something else in the place of what there is, and waits for `play`.
    pub fn load(self, source: impl Into<MediaSource>) {
        let source = source.into();
        self.change(|playback| playback.begin_loading(source));
        self.open_soon();
    }

    /// Plays, once there is enough to begin with. What has ended begins again, and what failed is tried
    /// again.
    pub fn play(self) {
        let has_failed = self.with_playback(Playback::has_failed);
        if has_failed == Some(true) {
            self.change(Playback::begin_loading_again);
            self.open();
        }
        self.ask_anew_to_be_heard();
        self.change(Playback::play);
        self.open_at_once();
    }

    pub fn pause(self) {
        self.change(Playback::pause);
    }

    /// Pauses if it plays, and plays if not, as the one button for both does.
    pub fn toggle(self) {
        if self.is_playing.get_untracked() {
            self.pause();
        } else {
            self.play();
        }
    }

    /// Goes to a place, and goes on there if it plays.
    pub fn seek(self, to: Duration) {
        self.change(|playback| playback.seek(to));
    }

    /// Goes on by so many seconds, or back by a negative number.
    pub fn seek_by(self, seconds: f32) {
        let by = Duration::from_secs_f32(seconds.abs());
        self.change(|playback| {
            playback.look();
            let from = playback.position();
            playback.seek(if seconds < 0.0 {
                from.saturating_sub(by)
            } else {
                from + by
            });
        });
    }

    /// Plays at another speed, from 0.25 to 4: a voice stays as high as it is.
    pub fn set_speed(self, speed: f32) {
        debug_assert!(speed > 0.0, "{speed} is no speed to play at: use `pause()`");
        let speed = speed.clamp(SLOWEST, FASTEST);
        self.set(|settings| settings.speed = speed);
    }

    /// Sets how loud it is beside what else is heard, from 0 to 1. The user has the volume of the phone.
    pub fn set_volume(self, volume: f32) {
        let volume = volume.clamp(0.0, 1.0);
        self.set(|settings| settings.volume = volume);
    }

    /// Begins again at the end, without a pause, until this is false.
    pub fn set_looping(self, is_looping: bool) {
        self.set(|settings| settings.is_looping = is_looping);
    }

    fn set(self, change: impl FnOnce(&mut Settings)) {
        self.change(|playback| {
            let mut settings = playback.settings();
            change(&mut settings);
            playback.change(settings);
        });
    }

    /// Returns whether it was told to play and nothing stopped it, also while it loads: for the button that
    /// pauses it then.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn is_playing(self) -> bool {
        self.is_playing.get()
    }

    /// Returns what it does, and why it does not play if it failed.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn state(self) -> PlayerState {
        self.state.get()
    }

    /// Returns why it does not play, if it failed.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn error(self) -> Option<Error> {
        match self.state() {
            PlayerState::Failed(error) => Some(error),
            _ => None,
        }
    }

    /// Returns how far it is. What reads it runs again as it goes on, some times a second.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn position(self) -> Duration {
        self.follow_position();
        self.position.get()
    }

    /// Returns how long it is, once that is known. What is sent live has no end.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn duration(self) -> Option<Duration> {
        self.loaded.with(|loaded| loaded.duration)
    }

    /// Returns the width and the height of its picture in pixels, if it is a film and that is known.
    #[cfg_attr(debug_assertions, track_caller)]
    pub fn film_size(self) -> Option<[f32; 2]> {
        self.loaded.with(|loaded| loaded.film_size)
    }

    #[cfg_attr(debug_assertions, track_caller)]
    pub fn speed(self) -> f32 {
        self.settings.with(|settings| settings.speed)
    }

    #[cfg_attr(debug_assertions, track_caller)]
    pub fn volume(self) -> f32 {
        self.settings.with(|settings| settings.volume)
    }

    #[cfg_attr(debug_assertions, track_caller)]
    pub fn is_looping(self) -> bool {
        self.settings.with(|settings| settings.is_looping)
    }

    /// Returns the part that was played, from 0 to 1, for a `slider(player.progress())`: what it is set to is
    /// where the player goes.
    pub fn progress(self) -> Signal<f32> {
        let read = move || {
            let duration = self.duration().unwrap_or_default().as_secs_f32();
            let position = self.position().as_secs_f32();
            if duration > 0.0 {
                position / duration
            } else {
                0.0
            }
        };
        let write = move |part: f32| {
            let duration = untrack(|| self.duration()).unwrap_or_default();
            let millis = duration.as_secs_f64() * f64::from(part.clamp(0.0, 1.0)) * 1_000.0;
            self.follow_finger(Duration::from_millis(millis.round() as u64));
        };
        binding(read, write)
    }

    // A film shows each place that a finger goes to, and a sound is heard where it rests.
    fn follow_finger(self, to: Duration) {
        let has_film = self.with_playback(Playback::has_film);
        if has_film == Some(true) {
            return self.seek(to);
        }
        self.change(|playback| playback.aim(to));
        let Some(inner) = self.inner() else { return };
        let go = move || self.change(Playback::send_seek);
        let later = unowned(|| after(PAUSE_AFTER_AIMING, go));
        if let Some(before) = inner.aiming.replace(Some(later)) {
            before.cancel();
        }
    }

    // Nothing is left of it once what made it has ended, and who still tells it something is not heard.
    fn inner(self) -> Option<Rc<Inner>> {
        let is_alive = self.inner.is_alive();
        is_alive.then(|| self.inner.get_untracked())
    }

    fn with_playback<R>(self, f: impl FnOnce(&Playback) -> R) -> Option<R> {
        Some(f(&self.inner()?.playback.borrow()))
    }

    pub(crate) fn change(self, change: impl FnOnce(&mut Playback)) {
        let Some(inner) = self.inner() else { return };
        change(&mut inner.playback.borrow_mut());
        self.ask_to_be_heard(&inner);
        let (shown, awaits_network) = {
            let playback = inner.playback.borrow();
            (playback.shown(), playback.awaits_network())
        };
        batch(|| {
            self.state.set(shown.state);
            self.is_playing.set(shown.is_playing);
            self.position.set(shown.position);
            self.loaded.set(shown.loaded);
            self.settings.set(shown.settings);
            self.has_begun.set(shown.has_begun);
            self.shows_film.set(shown.shows_film);
            self.awaits_network.set(awaits_network);
        });
        self.keep_time(&inner);
        self.keep_trying(&inner);
        self.show_outside(&inner);
    }

    fn ask_to_be_heard(self, inner: &Inner) {
        let wants_to_be = inner.playback.borrow().wants_to_be_heard();
        if inner.is_heard.replace(wants_to_be) == wants_to_be {
            return;
        }
        if !wants_to_be {
            session::leave(self);
        }
        let may_be = wants_to_be && session::join(self);
        inner.playback.borrow_mut().let_be_heard(may_be);
    }

    fn ask_anew_to_be_heard(self) {
        let may_be_heard = self.with_playback(Playback::may_be_heard);
        if let Some(inner) = self.inner().filter(|_| may_be_heard == Some(false)) {
            inner.is_heard.set(false);
        }
    }

    pub(crate) fn words(self) -> Option<Sender<Word>> {
        self.inner()?.words.clone()
    }

    fn hear(self, word: Word) {
        match word {
            Word::Told(told) => self.hear_of(told),
            Word::News(news) => session::follow(self, news),
            Word::Pressed(button) => controls::press(self, button),
        }
    }

    fn hear_of(self, Told { load, event }: Told) {
        let is_wanted = self.with_playback(|playback| playback.engine.has_loaded(load));
        if is_wanted != Some(true) {
            return;
        }
        let was_stopped = event == Event::Stopped;
        self.change(|playback| playback.hear(event));
        if was_stopped {
            unowned(|| {
                after(PAUSE_FOR_A_REASON, move || {
                    if !session::is_interrupted() {
                        self.change(Playback::stay_stopped);
                    }
                })
            });
        }
    }

    fn open_soon(self) {
        let Some(inner) = self.inner() else { return };
        if Headless::is_asked() {
            return self.open();
        }
        let later = unowned(|| after(PAUSE_BEFORE_LOADING, move || self.open()));
        if let Some(before) = inner.opening.replace(Some(later)) {
            before.cancel();
        }
    }

    fn open_at_once(self) {
        let opening = self.inner().and_then(|inner| inner.opening.take());
        if opening.is_some_and(Timer::cancel) {
            self.open();
        }
    }

    fn open(self) {
        let Some(inner) = self.inner() else { return };
        let mut playback = inner.playback.borrow_mut();
        let Some(source) = playback.source().cloned() else {
            return;
        };
        if Headless::is_asked() {
            return playback.engine.open_in_test(&source);
        }
        match source {
            MediaSource::Url(url) => playback.engine.open(&Place::Address(url)),
            MediaSource::File(path) if !path.exists() => playback.engine.fail(Error::NotFound),
            MediaSource::File(path) => playback.engine.open(&Place::File(path)),
            MediaSource::Static(bytes) => self.open_bytes(&inner, bytes),
            MediaSource::Bytes(bytes) => self.open_bytes(&inner, bytes),
        }
    }

    fn open_bytes(self, inner: &Inner, bytes: impl AsRef<[u8]> + Send + 'static) {
        let folder = cache_directory().join("media");
        let written = move || write_once(bytes.as_ref(), &folder);
        let open = async move {
            let file = background(written).await;
            let Some(inner) = self.inner() else { return };
            let engine = &mut inner.playback.borrow_mut().engine;
            match file {
                Ok(path) => engine.open(&Place::File(path)),
                Err(error) => engine.fail(Error::Failed(error.to_string())),
            }
        };
        inner.scope.run(|| spawn(open));
    }
}
