//! Short sounds, which are loaded ahead.

use std::cell::RefCell;
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::Duration;

use aratu_ui::{Headless, after_or_at_end, launch_number, on_cleanup};

use crate::{MediaSource, platform, test_phone};

// For a screen that is opened again, and for the sound of the tap that closed it.
const PAUSE_BEFORE_UNLOADING: Duration = Duration::from_secs(10);

/// A short sound, such as that of a key or a bell, which is loaded ahead and heard at once. It is silent if
/// the phone is, and what other apps play goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sound {
    number: u32,
    volume: f32,
}

struct SharedSound {
    number: u32,
    launch: u32,
    source: MediaSource,
    users: usize,
}

#[derive(Default)]
struct SharedSounds(Vec<SharedSound>);

// Of a process, which can have an app in each of several activities.
static LAST_NUMBER: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static SOUNDS: RefCell<SharedSounds> = RefCell::default();
}

impl Sound {
    /// Loads a sound of some seconds at most, from bytes that are in the app or from a file: make it with
    /// the screen that plays it. The same bytes are loaded once.
    #[track_caller]
    pub fn new(source: impl Into<MediaSource>) -> Self {
        let source = source.into();
        debug_assert!(
            !matches!(source, MediaSource::Url(_)),
            "a `Sound` is in the app or in a file, to be heard at once, and {source:?} is an address. A \
             `Player` plays that"
        );
        let (number, is_new) = SOUNDS.with_borrow_mut(|sounds| sounds.add_user_of(&source));
        if is_new && !Headless::is_running() {
            platform::sounds::load(number, source);
        }
        on_cleanup(move || leave(number));
        Self {
            number,
            volume: 1.0,
        }
    }

    /// Returns the sound as loud as this beside what else is heard, from 0 to 1.
    pub fn volume(self, volume: f32) -> Self {
        Self {
            volume: volume.clamp(0.0, 1.0),
            ..self
        }
    }

    /// Plays it, also while it is still heard from the last time.
    pub fn play(self) {
        if Headless::is_running() {
            let source = SOUNDS.with_borrow(|sounds| sounds.source_of(self.number));
            test_phone::note_played(source);
        } else {
            platform::sounds::play(self.number, self.volume);
        }
    }
}

impl SharedSounds {
    fn add_user_of(&mut self, source: &MediaSource) -> (u32, bool) {
        let launch = launch_number();
        self.0.retain(|sound| sound.launch == launch);
        if let Some(known) = self.0.iter_mut().find(|sound| sound.source == *source) {
            known.users += 1;
            return (known.number, false);
        }
        let number = LAST_NUMBER.fetch_add(1, Ordering::Relaxed);
        self.0.push(SharedSound {
            number,
            launch,
            source: source.clone(),
            users: 1,
        });
        (number, true)
    }

    fn source_of(&self, number: u32) -> Option<MediaSource> {
        let mut sounds = self.0.iter();
        let sound = sounds.find(|sound| sound.number == number)?;
        Some(sound.source.clone())
    }

    fn remove_user_of(&mut self, number: u32) -> bool {
        let mut sounds = self.0.iter_mut();
        let sound = sounds.find(|sound| sound.number == number);
        sound.is_some_and(|sound| {
            sound.users -= 1;
            sound.users == 0
        })
    }

    fn take_unused(&mut self, number: u32) -> bool {
        let before = self.0.len();
        self.0
            .retain(|sound| sound.number != number || sound.users > 0);
        self.0.len() < before
    }
}

fn leave(number: u32) {
    if SOUNDS.with_borrow_mut(|sounds| sounds.remove_user_of(number)) {
        after_or_at_end(PAUSE_BEFORE_UNLOADING, move || unload_if_unused(number));
    }
}

fn unload_if_unused(number: u32) {
    let is_gone = SOUNDS.with_borrow_mut(|sounds| sounds.take_unused(number));
    if is_gone && !Headless::is_running() {
        platform::sounds::unload(number);
    }
}
