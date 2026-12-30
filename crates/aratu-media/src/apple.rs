//! `AVQueuePlayer`, on iOS and macOS. A loop is a queue that gets a copy of its item before each end.

mod audio_thread;
pub(crate) mod controls;
mod failure;
mod film;
pub(crate) mod framework;
mod observer;
#[cfg(target_os = "ios")]
pub(crate) mod session;
pub(crate) mod sounds;
mod time;

use std::ffi::c_void;
use std::path::Path;
use std::time::Duration;

use aratu_system::text_of_framework;
use aratu_ui::NativeView;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSArray, NSDictionary, NSNumber, NSString, NSURL};

use crate::engine::SystemEngine;
use crate::event::{Error, Event, Tell};
use crate::source::Place;
use framework::load_players;
use observer::Observer;
use time::MediaTime;

#[cfg(target_os = "macos")]
pub(crate) mod session {
    use crate::session::{News, TellNews};

    pub(crate) fn ask(tell: TellNews) {
        tell(News::Granted);
    }

    pub(crate) fn leave() {}

    pub(super) fn be_heard_beside_others() {}
}

const ADVANCE_AT_END: isize = 0;
const PAUSE_AT_END: isize = 1;
const OBSERVED_KEYS: [&str; 4] = [
    "timeControlStatus",
    "currentItem",
    "currentItem.status",
    "currentItem.presentationSize",
];

pub struct Engine {
    player: Retained<AnyObject>,
    observer: Retained<Observer>,
}

impl SystemEngine for Engine {
    fn new(tell: Tell) -> Self {
        load_players();
        // SAFETY: the class has this initializer and these properties.
        let player: Retained<AnyObject> = unsafe {
            let player: Retained<AnyObject> = msg_send![class!(AVQueuePlayer), new];
            let _: () = msg_send![&*player, setPreventsDisplaySleepDuringVideoPlayback: false];
            let _: () = msg_send![&*player, setActionAtItemEnd: PAUSE_AT_END];
            player
        };
        let observer = Observer::new(&player, tell);
        for key in OBSERVED_KEYS {
            // SAFETY: the observer outlives the observation, which ends in `drop`.
            unsafe {
                let _: () = msg_send![
                    &*player,
                    addObserver: &*observer,
                    forKeyPath: &*NSString::from_str(key),
                    options: 0_usize,
                    context: std::ptr::null_mut::<c_void>()
                ];
            }
        }
        Self { player, observer }
    }

    fn open(&self, load: u32, place: &Place) {
        self.observer.begin_load(load);
        let url = match place {
            Place::Address(address) => NSURL::URLWithString(&NSString::from_str(address)),
            Place::File(path) => Some(url_of_file(path)),
        };
        let Some(url) = url else {
            let error = Error::Failed("it is not an address".into());
            return self.observer.tell(Event::Failed(error));
        };
        let is_near = NSNumber::new_bool(matches!(place, Place::File(_)));
        // SAFETY: the classes have these methods, and the key takes a number.
        unsafe {
            let options = NSDictionary::from_slices(
                &[text_of_framework(
                    c"AVURLAssetPreferPreciseDurationAndTimingKey",
                )],
                &[&*is_near],
            );
            let asset: Retained<AnyObject> =
                msg_send![class!(AVURLAsset), URLAssetWithURL: &*url, options: &*options];
            let item: Retained<AnyObject> =
                msg_send![class!(AVPlayerItem), playerItemWithAsset: &*asset];
            let at_the_end: Option<&AnyObject> = None;
            let _: () = msg_send![&*self.player, insertItem: &*item, afterItem: at_the_end];
        }
    }

    fn film_view(&self) -> NativeView {
        film::view_of(self.player.clone(), self.observer.clone())
    }

    fn unload(&self) {
        self.pause();
        // SAFETY: the player has this method.
        let _: () = unsafe { msg_send![&*self.player, removeAllItems] };
    }

    fn play(&self, speed: f32) {
        self.observer.set_told_to_play(true);
        // SAFETY: the player has this property, and plays at once.
        let _: () = unsafe { msg_send![&*self.player, setRate: speed] };
    }

    fn pause(&self) {
        self.observer.set_told_to_play(false);
        // SAFETY: the player has this method.
        let _: () = unsafe { msg_send![&*self.player, pause] };
    }

    fn seek(&self, to: Duration) {
        let tell_sought = self.observer.teller_of(Event::Sought);
        let on_there = RcBlock::new(move |_has_arrived: Bool| tell_sought());
        // SAFETY: the player has this method, and calls the block once, also when it does not get there.
        unsafe {
            let _: () = msg_send![
                &*self.player,
                seekToTime: MediaTime::from(to),
                toleranceBefore: MediaTime::ZERO,
                toleranceAfter: MediaTime::ZERO,
                completionHandler: &*on_there
            ];
        }
    }

    fn set_volume(&self, volume: f32) {
        // SAFETY: the player has these properties. One that is muted takes nothing from other apps.
        unsafe {
            let _: () = msg_send![&*self.player, setVolume: volume];
            let _: () = msg_send![&*self.player, setMuted: volume <= 0.0];
        }
    }

    fn set_looping(&self, is_looping: bool) {
        self.observer.set_looping(is_looping);
        let at_end = if is_looping {
            ADVANCE_AT_END
        } else {
            PAUSE_AT_END
        };
        // SAFETY: the player has these methods, and the items are those of its queue.
        unsafe {
            let _: () = msg_send![&*self.player, setActionAtItemEnd: at_end];
            if is_looping {
                return observer::queue_another_turn(&self.player);
            }
            let queue: Retained<NSArray<AnyObject>> = msg_send![&*self.player, items];
            for next in queue.iter().skip(1) {
                let _: () = msg_send![&*self.player, removeItem: &*next];
            }
        }
    }

    fn position(&self) -> Option<Duration> {
        // SAFETY: the player has this method, which returns a `CMTime`.
        let time: MediaTime = unsafe { msg_send![&*self.player, currentTime] };
        time.to_duration()
    }
}

impl Drop for Engine {
    fn drop(&mut self) {
        for key in OBSERVED_KEYS {
            // SAFETY: `new` added the observer for each of these keys.
            unsafe {
                let _: () = msg_send![
                    &*self.player,
                    removeObserver: &*self.observer,
                    forKeyPath: &*NSString::from_str(key)
                ];
            }
        }
        self.observer.stop();
        self.unload();
    }
}

fn url_of_file(path: &Path) -> Retained<NSURL> {
    NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()))
}
