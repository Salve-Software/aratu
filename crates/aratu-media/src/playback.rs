//! What a player is told and what it hears, and what comes of both. It knows no signals and no system.

use std::time::Duration;

use crate::MediaSource;
use crate::controls::Doing;
use crate::engine::Engine;
use crate::event::{Error, Event, Loaded};

/// What a player does. `play` may be called in each of them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum PlayerState {
    /// It finds out what there is to play, and how long that is.
    Loading,
    Paused,
    Playing,
    /// It would play, and waits for the network.
    Waiting,
    Ended,
    Failed(Error),
}

#[derive(Clone, Debug, Default, PartialEq)]
enum Stage {
    #[default]
    Empty,
    Loading,
    Ready,
    Lost,
    Ended,
    Failed(Error),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Settings {
    pub(crate) speed: f32,
    pub(crate) volume: f32,
    pub(crate) is_looping: bool,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            speed: 1.0,
            volume: 1.0,
            is_looping: false,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Shown {
    pub(crate) state: PlayerState,
    pub(crate) is_playing: bool,
    pub(crate) position: Duration,
    pub(crate) loaded: Loaded,
    pub(crate) has_begun: bool,
    pub(crate) shows_film: bool,
    pub(crate) settings: Settings,
}

pub(crate) struct Playback {
    pub(crate) engine: Engine,
    source: Option<MediaSource>,
    stage: Stage,
    loaded: Loaded,
    settings: Settings,
    is_wanted: bool,
    is_waiting: bool,
    is_lost: bool,
    is_interrupted: bool,
    may_be_heard: bool,
    has_begun: bool,
    shows_film: bool,
    position: Duration,
    aim: Option<Duration>,
    is_seeking: bool,
}

impl Playback {
    pub(crate) fn new(engine: Engine) -> Self {
        Self {
            engine,
            source: None,
            stage: Stage::Empty,
            loaded: Loaded::default(),
            settings: Settings::default(),
            is_wanted: false,
            is_waiting: false,
            is_lost: false,
            is_interrupted: false,
            may_be_heard: false,
            has_begun: false,
            shows_film: false,
            position: Duration::ZERO,
            aim: None,
            is_seeking: false,
        }
    }

    pub(crate) fn shown(&self) -> Shown {
        Shown {
            state: self.state(),
            is_playing: self.is_playing(),
            position: self.position,
            loaded: self.loaded,
            has_begun: self.has_begun,
            shows_film: self.shows_film,
            settings: self.settings,
        }
    }

    fn state(&self) -> PlayerState {
        match &self.stage {
            Stage::Lost | Stage::Loading if self.is_lost => PlayerState::Waiting,
            Stage::Lost | Stage::Loading => PlayerState::Loading,
            Stage::Ready if self.is_playing() && self.is_waiting => PlayerState::Waiting,
            Stage::Ready if self.is_playing() => PlayerState::Playing,
            Stage::Empty | Stage::Ready => PlayerState::Paused,
            Stage::Ended => PlayerState::Ended,
            Stage::Failed(error) => PlayerState::Failed(error.clone()),
        }
    }

    pub(crate) fn is_playing(&self) -> bool {
        self.is_wanted && !self.is_interrupted
    }

    pub(crate) fn doing(&self) -> Doing {
        if !self.is_wanted {
            Doing::Paused
        } else if self.is_interrupted {
            Doing::Interrupted
        } else if self.stage == Stage::Ready && !self.is_waiting {
            Doing::Playing
        } else {
            Doing::Waiting
        }
    }

    pub(crate) fn moves(&self) -> bool {
        self.is_let_play() && !self.is_waiting
    }

    fn is_let_play(&self) -> bool {
        self.stage == Stage::Ready && self.is_playing() && (self.is_silent() || self.may_be_heard)
    }

    fn is_silent(&self) -> bool {
        self.settings.volume <= 0.0
    }

    // While it loads, the music of another app goes on.
    pub(crate) fn wants_to_be_heard(&self) -> bool {
        let has_something = matches!(self.stage, Stage::Ready | Stage::Lost) || self.is_lost;
        self.is_wanted && has_something && !self.is_silent()
    }

    pub(crate) fn may_be_heard(&self) -> bool {
        self.may_be_heard
    }

    pub(crate) fn let_be_heard(&mut self, may_be_heard: bool) {
        let before = std::mem::replace(&mut self.may_be_heard, may_be_heard);
        if may_be_heard && !before {
            self.play_if_ready();
        }
    }

    pub(crate) fn has_film(&self) -> bool {
        self.loaded.film_size.is_some()
    }

    pub(crate) fn position(&self) -> Duration {
        self.position
    }

    pub(crate) fn source(&self) -> Option<&MediaSource> {
        self.source.as_ref()
    }

    pub(crate) fn settings(&self) -> Settings {
        self.settings
    }

    pub(crate) fn has_failed(&self) -> bool {
        matches!(self.stage, Stage::Failed(_))
    }

    pub(crate) fn is_lost(&self) -> bool {
        self.stage == Stage::Lost
    }

    pub(crate) fn awaits_network(&self) -> bool {
        self.is_lost || self.stage == Stage::Failed(Error::Unreachable)
    }

    pub(crate) fn begin_loading(&mut self, source: MediaSource) {
        self.engine.unload();
        self.source = Some(source);
        self.stage = Stage::Loading;
        self.loaded = Loaded::default();
        self.is_wanted = false;
        self.is_waiting = false;
        self.is_lost = false;
        self.is_interrupted = false;
        self.has_begun = false;
        self.shows_film = false;
        self.position = Duration::ZERO;
        self.aim = None;
        self.is_seeking = false;
    }

    pub(crate) fn begin_loading_again(&mut self) {
        self.engine.unload();
        self.stage = Stage::Loading;
        self.is_waiting = false;
        self.shows_film = false;
        self.aim = (!self.position.is_zero()).then_some(self.position);
        self.is_seeking = false;
    }

    pub(crate) fn play(&mut self) {
        if self.stage == Stage::Empty {
            return;
        }
        self.is_wanted = true;
        self.is_interrupted = false;
        self.has_begun = true;
        if self.stage == Stage::Ended {
            self.seek(Duration::ZERO);
        }
        self.play_if_ready();
    }

    fn play_if_ready(&mut self) {
        if self.is_let_play() {
            self.is_waiting = false;
            self.engine.play(self.settings.speed);
        }
    }

    pub(crate) fn pause(&mut self) {
        self.stop();
        self.is_wanted = false;
        self.is_interrupted = false;
        if self.is_lost {
            self.give_up();
        }
    }

    fn stop(&mut self) {
        if self.stage == Stage::Ready && self.is_playing() {
            self.look();
            self.engine.pause();
        }
    }

    pub(crate) fn interrupt(&mut self) {
        self.stop();
        self.is_interrupted = self.is_wanted;
        self.may_be_heard = false;
    }

    pub(crate) fn go_on(&mut self) {
        self.may_be_heard = true;
        if std::mem::take(&mut self.is_interrupted) {
            self.play_if_ready();
        }
    }

    pub(crate) fn stay_stopped(&mut self) {
        if std::mem::take(&mut self.is_interrupted) {
            self.is_wanted = false;
        }
    }

    pub(crate) fn seek(&mut self, to: Duration) {
        self.aim(to);
        self.send_seek();
    }

    // Shows another position, where it only goes with `send_seek`.
    pub(crate) fn aim(&mut self, to: Duration) {
        let to = self.loaded.duration.map_or(to, |duration| to.min(duration));
        self.position = to;
        self.aim = Some(to);
        self.has_begun |= self.has_film();
        if self.stage == Stage::Ended {
            self.stage = Stage::Ready;
        }
    }

    // One at a time: a system that gets one for each move of a finger shows none of them.
    pub(crate) fn send_seek(&mut self) {
        if self.stage == Stage::Ready
            && !self.is_seeking
            && let Some(to) = self.aim.take()
        {
            self.is_seeking = true;
            self.engine.seek(to);
        }
    }

    pub(crate) fn change(&mut self, settings: Settings) {
        let before = std::mem::replace(&mut self.settings, settings);
        if before.volume != settings.volume {
            self.engine.set_volume(settings.volume);
        }
        if before.is_looping != settings.is_looping {
            self.engine.set_looping(settings.is_looping);
        }
        if before.speed != settings.speed && self.moves() {
            self.play_if_ready();
        }
    }

    pub(crate) fn look(&mut self) {
        if self.stage == Stage::Ready
            && self.aim.is_none()
            && !self.is_seeking
            && let Some(position) = self.engine.position()
        {
            let duration = self.loaded.duration;
            self.position = duration.map_or(position, |duration| position.min(duration));
        }
    }

    pub(crate) fn round_to(&mut self, position: Duration, within: Duration) {
        if self.position.abs_diff(position) <= within {
            self.position = position;
        }
    }

    pub(crate) fn duration(&self) -> Option<Duration> {
        self.loaded.duration
    }

    pub(crate) fn hear(&mut self, event: Event) {
        match event {
            Event::Ready(loaded) => self.become_ready(loaded),
            Event::FilmSize(size) => self.loaded.film_size = Some(size),
            Event::FilmShown => self.shows_film = true,
            Event::Started => {
                self.is_waiting = false;
                self.look();
            }
            Event::Waiting => {
                self.look();
                self.is_waiting = true;
            }
            Event::Stopped => {
                self.look();
                self.is_interrupted = self.is_wanted;
            }
            Event::Sought => self.end_seek(),
            Event::Ended if self.settings.is_looping => {}
            Event::Ended => {
                self.stage = Stage::Ended;
                self.is_wanted = false;
                self.aim = None;
                self.is_seeking = false;
                self.position = self.loaded.duration.unwrap_or(self.position);
            }
            Event::Failed(error) => self.fail(error),
            Event::ServerDied => self.lose(),
        }
    }

    fn become_ready(&mut self, loaded: Loaded) {
        self.stage = Stage::Ready;
        self.is_lost = false;
        self.loaded = Loaded {
            duration: loaded.duration,
            film_size: loaded.film_size.or(self.loaded.film_size),
        };
        self.engine.set_volume(self.settings.volume);
        self.engine.set_looping(self.settings.is_looping);
        self.send_seek();
        self.play_if_ready();
    }

    fn end_seek(&mut self) {
        self.is_seeking = false;
        self.send_seek();
    }

    // One that was heard already goes on as the network comes back.
    fn fail(&mut self, error: Error) {
        let was_there = self.stage == Stage::Ready || self.is_lost;
        if error == Error::Unreachable && self.is_wanted && was_there {
            self.lose();
        } else {
            self.stage = Stage::Failed(error);
            self.is_wanted = false;
            self.is_lost = false;
            self.shows_film = false;
        }
    }

    fn lose(&mut self) {
        self.stage = Stage::Lost;
        self.is_lost = true;
        self.is_waiting = false;
    }

    pub(crate) fn give_up(&mut self) {
        self.stage = Stage::Failed(Error::Unreachable);
        self.is_wanted = false;
        self.is_lost = false;
    }
}
