//! What `AVAudioSession` tells, on the audio thread. It is there on iOS alone.

use std::ffi::CStr;
use std::sync::Once;

use aratu_system::{sound_session, text_of_framework};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::{class, msg_send};
use objc2_foundation::{NSDictionary, NSNotification, NSNumber, NSString};

use super::audio_thread::on_audio_thread;
use super::framework::load_players;
use crate::session::{News, tell};

const HAS_ENDED: isize = 0;
const MAY_GO_ON: isize = 1;
const WAS_SUSPENDED: isize = 1;
const DEVICE_IS_GONE: isize = 2;

pub(crate) fn ask() {
    on_audio_thread(|| {
        static LISTENS: Once = Once::new();
        LISTENS.call_once(listen_to_system);
        tell(if sound_session::set_played(true) {
            News::Granted
        } else {
            News::Stopped
        });
    });
}

pub(crate) fn leave() {
    on_audio_thread(|| {
        sound_session::set_played(false);
    });
}

pub(super) fn be_heard_beside_others() {
    sound_session::be_heard_beside_others();
}

fn listen_to_system() {
    load_players();
    listen_to(c"AVAudioSessionInterruptionNotification", |told| {
        let number = |key: &CStr| number_in(told, key);
        if number(c"AVAudioSessionInterruptionTypeKey") != HAS_ENDED {
            let reason = number(c"AVAudioSessionInterruptionReasonKey");
            if reason != WAS_SUSPENDED {
                tell(News::Interrupted);
            }
        } else if number(c"AVAudioSessionInterruptionOptionKey") & MAY_GO_ON == 0 {
            tell(News::Stopped);
        } else {
            on_audio_thread(|| {
                let is_heard = sound_session::is_played() && sound_session::set_played(true);
                tell(if is_heard {
                    News::MayGoOn
                } else {
                    News::Stopped
                });
            });
        }
    });
    listen_to(c"AVAudioSessionRouteChangeNotification", |told| {
        if number_in(told, c"AVAudioSessionRouteChangeReasonKey") == DEVICE_IS_GONE {
            tell(News::Stopped);
        }
    });
    listen_to(c"AVAudioSessionMediaServicesWereResetNotification", |_| {
        on_audio_thread(|| {
            sound_session::forget();
            tell(News::Forgotten);
        });
    });
}

fn listen_to(name: &CStr, hear: impl Fn(&NSNotification) + 'static) {
    let hear = RcBlock::new(move |told: std::ptr::NonNull<NSNotification>| {
        // SAFETY: the center gives a notification that lives as long as the call.
        hear(unsafe { told.as_ref() });
    });
    let (of_any, on_its_thread): (Option<&AnyObject>, Option<&AnyObject>) = (None, None);
    // SAFETY: the center has this method, and keeps the block for as long as the app runs.
    unsafe {
        let center: Retained<AnyObject> = msg_send![class!(NSNotificationCenter), defaultCenter];
        let _: Retained<AnyObject> = msg_send![
            &*center,
            addObserverForName: text_of_framework(name),
            object: of_any,
            queue: on_its_thread,
            usingBlock: &*hear
        ];
    }
}

fn number_in(told: &NSNotification, key: &CStr) -> isize {
    let Some(information) = told.userInfo() else {
        return 0;
    };
    let information: &NSDictionary = &information;
    let key: &NSString = text_of_framework(key);
    // SAFETY: the value of each of these keys is a number.
    let number: Option<Retained<NSNumber>> = unsafe { msg_send![information, objectForKey: key] };
    number.map_or(0, |number| number.as_isize())
}
