//! What the system shows of a player outside of the app: on the lock screen, on headphones and in a car.

use std::cell::RefCell;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use aratu_ui::{Headless, Sender, launch_number, listen, now, unowned};

use crate::{MediaSource, Player, platform, test_phone};

// The system goes on counting by itself, and is told only of what it cannot know.
const NOTICED: Duration = Duration::from_secs(1);
const STEP: f32 = 15.0;

/// What the lock screen, headphones and a car show of what plays.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct NowPlaying {
    pub(crate) title: String,
    pub(crate) artist: String,
    pub(crate) album: String,
    pub(crate) artwork: Option<MediaSource>,
}

impl NowPlaying {
    pub fn new(title: impl Into<String>) -> Self {
        Self {
            title: title.into(),
            ..Self::default()
        }
    }

    pub fn artist(mut self, artist: impl Into<String>) -> Self {
        self.artist = artist.into();
        self
    }

    pub fn album(mut self, album: impl Into<String>) -> Self {
        self.album = album.into();
        self
    }

    /// Shows an image beside it: an address, a file or the bytes of one, square and of some 600 pixels.
    pub fn artwork(mut self, artwork: impl Into<MediaSource>) -> Self {
        self.artwork = Some(artwork.into());
        self
    }
}

impl From<&str> for NowPlaying {
    fn from(title: &str) -> Self {
        Self::new(title)
    }
}

impl From<String> for NowPlaying {
    fn from(title: String) -> Self {
        Self::new(title)
    }
}

/// A button outside of the app, on the lock screen, on headphones or in a car.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum MediaButton {
    Play,
    Pause,
    /// The one of headphones, for both.
    Toggle,
    Next,
    Previous,
    Forward,
    Back,
    SeekTo(Duration),
}

// One that waits does so for the network, and one that is interrupted for the end of a call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Doing {
    Paused,
    Playing,
    Waiting,
    Interrupted,
}

#[derive(Clone)]
pub struct Shown {
    pub what: Rc<NowPlaying>,
    pub artwork: Option<Arc<[u8]>>,
    pub doing: Doing,
    pub position: Duration,
    pub duration: Option<Duration>,
    pub speed: f32,
    pub has_next: bool,
    pub has_previous: bool,
}

impl Shown {
    pub(crate) fn has(&self, button: MediaButton) -> bool {
        let is_alone = !self.has_next && !self.has_previous;
        match button {
            MediaButton::Play | MediaButton::Pause | MediaButton::Toggle => true,
            MediaButton::Next => self.has_next,
            MediaButton::Previous => self.has_previous,
            MediaButton::Forward | MediaButton::Back => is_alone && self.duration.is_some(),
            MediaButton::SeekTo(_) => self.duration.is_some(),
        }
    }

    pub(crate) fn rate(&self) -> f32 {
        if self.doing == Doing::Playing {
            self.speed
        } else {
            0.0
        }
    }

    fn is_as_told(&self, before: &Self, since: Duration) -> bool {
        let expected = before.position + since.mul_f32(before.rate());
        let expected = before.duration.map_or(expected, |end| expected.min(end));
        let buttons = |it: &Self| [it.has_next, it.has_previous];
        let has_artwork = |it: &Self| it.artwork.is_some();
        Rc::ptr_eq(&self.what, &before.what)
            && has_artwork(self) == has_artwork(before)
            && buttons(self) == buttons(before)
            && (self.doing, self.duration, self.speed)
                == (before.doing, before.duration, before.speed)
            && expected.abs_diff(self.position) < NOTICED
    }
}

pub(crate) type TellPress = Arc<dyn Fn(MediaButton) + Send + Sync>;

#[derive(Default)]
struct Controls {
    launch: u32,
    owner: Option<Player>,
    told: Option<(Shown, Instant)>,
    pressed: Option<Sender<MediaButton>>,
}

thread_local! {
    static CONTROLS: RefCell<Controls> = RefCell::default();
}

fn with_controls<R>(f: impl FnOnce(&mut Controls) -> R) -> R {
    CONTROLS.with_borrow_mut(|controls| {
        let launch = launch_number();
        if controls.launch != launch {
            *controls = Controls {
                launch,
                ..Controls::default()
            };
        }
        f(controls)
    })
}

fn teller() -> TellPress {
    let known = with_controls(|controls| controls.pressed.clone());
    let pressed = known.filter(Sender::is_heard).unwrap_or_else(|| {
        let pressed = unowned(|| listen(press));
        with_controls(|controls| controls.pressed = Some(pressed.clone()));
        pressed
    });
    Arc::new(move |button| pressed.send(button))
}

pub(crate) fn follow(player: Player, shown: Shown) {
    let is_news = with_controls(|controls| {
        let is_owner = controls.owner == Some(player);
        if !is_owner && shown.doing == Doing::Paused {
            return false;
        }
        let told = controls.told.as_ref().filter(|_| is_owner);
        let is_as_told =
            told.is_some_and(|(before, at)| shown.is_as_told(before, now().duration_since(*at)));
        controls.owner = Some(player);
        !is_as_told
    });
    if is_news {
        with_controls(|controls| controls.told = Some((shown.clone(), now())));
        let tell = teller();
        if Headless::is_running() {
            test_phone::show_outside(&shown.what, tell);
        } else {
            platform::controls::show(&shown, tell);
        }
    }
}

pub(crate) fn leave(player: Player) {
    let was_there = with_controls(|controls| {
        let is_owner = controls.owner == Some(player);
        if is_owner {
            (controls.owner, controls.told) = (None, None);
        }
        is_owner
    });
    if !was_there {
        return;
    }
    if Headless::is_running() {
        test_phone::hide_outside();
    } else {
        platform::controls::hide();
    }
}

fn press(button: MediaButton) {
    let Some(player) = with_controls(|controls| controls.owner) else {
        return;
    };
    match button {
        MediaButton::Play => player.play(),
        MediaButton::Pause => player.pause(),
        MediaButton::Toggle => player.toggle(),
        MediaButton::Next => player.go_next(),
        MediaButton::Previous => player.go_previous(),
        MediaButton::Forward => player.seek_by(STEP),
        MediaButton::Back => player.seek_by(-STEP),
        MediaButton::SeekTo(to) => player.seek(to),
    }
}
