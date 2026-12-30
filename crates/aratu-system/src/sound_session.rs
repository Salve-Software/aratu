//! `AVAudioSession`, which the players of an app share with its microphone. It is there on iOS alone.

use std::ffi::CStr;
use std::sync::{Mutex, MutexGuard, PoisonError};

use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject, Bool};
use objc2_foundation::NSError;

use crate::Microphone;
use crate::apple::{load_system_framework, text_of_framework};

const NO_OPTIONS: usize = 0;
const TELL_OTHERS: usize = 1;
const FROM_A_HEADSET: usize = 0x4;
const TO_THE_SPEAKER: usize = 0x8;

// That of the system stops what other apps play as soon as a key clicks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    OfTheSystem,
    BesideOthers,
    InPlaceOfOthers,
    WithMicrophone,
}

struct Session {
    now: Category,
    of_players: Category,
    is_played: bool,
    microphone: Microphone,
}

static SESSION: Mutex<Session> = Mutex::new(Session {
    now: Category::OfTheSystem,
    of_players: Category::OfTheSystem,
    is_played: false,
    microphone: Microphone::Closed,
});

fn session() -> MutexGuard<'static, Session> {
    SESSION.lock().unwrap_or_else(PoisonError::into_inner)
}

fn of_the_system() -> Retained<AnyObject> {
    let find = || AnyClass::get(c"AVAudioSession");
    let class = find().unwrap_or_else(|| {
        load_system_framework("AVFoundation");
        find().expect("a class of iOS")
    });
    // SAFETY: the class has one session, which is always there.
    unsafe { msg_send![class, sharedInstance] }
}

fn set_active(is_active: bool) -> bool {
    let options = if is_active { NO_OPTIONS } else { TELL_OTHERS };
    let no_error: *mut *mut NSError = std::ptr::null_mut();
    let session = of_the_system();
    // SAFETY: the session has this method.
    let is_done: Bool = unsafe {
        msg_send![&*session, setActive: is_active, withOptions: options, error: no_error]
    };
    is_done.as_bool()
}

impl Session {
    // An open microphone keeps its own, with which players are heard too: another would end the recording.
    fn choose_category(&mut self) {
        let wanted = match self.microphone {
            Microphone::Closed => self.of_players,
            Microphone::Paused | Microphone::Open => Category::WithMicrophone,
        };
        if self.now == wanted {
            return;
        }
        let (name, options): (&CStr, usize) = match wanted {
            Category::OfTheSystem => (c"AVAudioSessionCategorySoloAmbient", NO_OPTIONS),
            Category::BesideOthers => (c"AVAudioSessionCategoryAmbient", NO_OPTIONS),
            Category::InPlaceOfOthers => (c"AVAudioSessionCategoryPlayback", NO_OPTIONS),
            Category::WithMicrophone => (
                c"AVAudioSessionCategoryPlayAndRecord",
                FROM_A_HEADSET | TO_THE_SPEAKER,
            ),
        };
        let session = of_the_system();
        let name = text_of_framework(name);
        let no_error: *mut *mut NSError = std::ptr::null_mut();
        // SAFETY: the session has this method, the name is one of its categories, and that one allows the options.
        let _: Bool = unsafe {
            msg_send![&*session, setCategory: name, withOptions: options, error: no_error]
        };
        self.now = wanted;
    }
}

/// Lets the app be heard in place of other apps, or gives that back. Returns whether it is heard.
pub fn set_played(is_played: bool) -> bool {
    let mut session = session();
    if is_played {
        session.of_players = Category::InPlaceOfOthers;
        session.choose_category();
        session.is_played = set_active(true);
        return session.is_played;
    }
    session.is_played = false;
    if session.microphone != Microphone::Open {
        set_active(false);
    }
    session.of_players = Category::BesideOthers;
    session.choose_category();
    false
}

pub fn is_played() -> bool {
    session().is_played
}

/// Lets short sounds be heard with the music of other apps, if nothing else was chosen yet.
pub fn be_heard_beside_others() {
    let mut session = session();
    if session.of_players == Category::OfTheSystem {
        session.of_players = Category::BesideOthers;
        session.choose_category();
    }
}

/// Begins anew after the system's server of sound did, which has forgotten all.
pub fn forget() {
    let mut session = session();
    session.now = Category::OfTheSystem;
    session.of_players = Category::OfTheSystem;
}

pub(crate) fn set_microphone(microphone: Microphone) -> bool {
    let mut session = session();
    session.microphone = microphone;
    if microphone == Microphone::Open {
        session.choose_category();
        return set_active(true);
    }
    if !session.is_played {
        set_active(false);
    }
    session.choose_category();
    true
}
