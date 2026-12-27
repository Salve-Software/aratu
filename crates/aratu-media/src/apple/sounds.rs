//! `AVAudioPlayer`, with one that waits for each sound.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::Path;

use objc2::rc::{Allocated, Retained};
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSData, NSError, NSString};

use super::audio_thread::on_audio_thread;
use super::framework::load_players;
use super::session::be_heard_beside_others;
use crate::source::MediaSource;

const MOST_AT_ONCE: usize = 8;

thread_local! {
    static SOUNDS: RefCell<HashMap<u32, Voices>> = RefCell::default();
}

pub(crate) fn load(number: u32, source: MediaSource) {
    on_audio_thread(move || {
        be_heard_beside_others();
        let voices = Voices::new(&source);
        SOUNDS.with_borrow_mut(|sounds| sounds.insert(number, voices));
    });
}

pub(crate) fn play(number: u32, volume: f32) {
    on_audio_thread(move || {
        SOUNDS.with_borrow_mut(|sounds| {
            if let Some(voices) = sounds.get_mut(&number) {
                voices.play(volume);
            }
        });
    });
}

pub(crate) fn unload(number: u32) {
    on_audio_thread(move || {
        SOUNDS.with_borrow_mut(|sounds| sounds.remove(&number));
    });
}

#[derive(Default)]
pub struct Voices {
    data: Option<Retained<NSData>>,
    players: Vec<Retained<AnyObject>>,
}

impl Voices {
    pub fn new(source: &MediaSource) -> Self {
        load_players();
        let mut voices = Self {
            data: data_of(source),
            players: Vec::new(),
        };
        if !voices.add() {
            eprintln!("aratu: the system cannot play the sound {source:?}");
        }
        voices
    }

    fn add(&mut self) -> bool {
        let player = self.data.as_deref().and_then(player_of);
        self.players.extend(player.clone());
        player.is_some()
    }

    // The one that has played the longest begins anew if there are too many.
    pub fn play(&mut self, volume: f32) {
        let free = self.players.iter().position(|player| !is_playing(player));
        if self.players.is_empty() {
            return;
        }
        let player = self.players.remove(free.unwrap_or(0));
        // SAFETY: the player has these properties and this method.
        unsafe {
            let _: () = msg_send![&*player, setCurrentTime: 0.0_f64];
            let _: () = msg_send![&*player, setVolume: volume];
            let _: bool = msg_send![&*player, play];
        }
        self.players.push(player);
        if self.count_playing() == self.players.len() && self.players.len() < MOST_AT_ONCE {
            self.add();
        }
    }

    pub fn count_playing(&self) -> usize {
        let players = self.players.iter();
        players.filter(|player| is_playing(player)).count()
    }
}

fn is_playing(player: &AnyObject) -> bool {
    // SAFETY: the player has this property.
    unsafe { msg_send![player, isPlaying] }
}

fn data_of(source: &MediaSource) -> Option<Retained<NSData>> {
    match source {
        MediaSource::Static(bytes) => Some(NSData::with_bytes(bytes)),
        MediaSource::Bytes(bytes) => Some(NSData::with_bytes(bytes)),
        MediaSource::File(path) => data_in(path),
        MediaSource::Url(_) => None,
    }
}

fn data_in(path: &Path) -> Option<Retained<NSData>> {
    NSData::dataWithContentsOfFile(&NSString::from_str(&path.to_string_lossy()))
}

fn player_of(data: &NSData) -> Option<Retained<AnyObject>> {
    let no_error: *mut *mut NSError = std::ptr::null_mut();
    // SAFETY: these are the initializer and a method of the class. It returns nil if it cannot play the data.
    unsafe {
        let player: Allocated<AnyObject> = msg_send![class!(AVAudioPlayer), alloc];
        let player: Option<Retained<AnyObject>> =
            msg_send![player, initWithData: data, error: no_error];
        let player = player?;
        let _: bool = msg_send![&*player, prepareToPlay];
        Some(player)
    }
}
