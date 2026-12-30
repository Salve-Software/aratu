//! `AVAudioSession`, on the audio thread. It is there on iOS alone.

use std::cell::Cell;
use std::ffi::CStr;
use std::sync::{Mutex, Once, PoisonError};

use aratu_system::text_of_framework;
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{AnyObject, Bool};
use objc2::{class, msg_send};
use objc2_foundation::{NSDictionary, NSError, NSNotification, NSNumber, NSString};

use super::audio_thread::on_audio_thread;
use super::framework::load_players;
use crate::session::{News, TellNews};

const NO_OPTIONS: usize = 0;
const TELL_OTHERS: usize = 1;
const HAS_ENDED: isize = 0;
const MAY_GO_ON: isize = 1;
const WAS_SUSPENDED: isize = 1;
const DEVICE_IS_GONE: isize = 2;

// That of the system stops what other apps play as soon as a key clicks.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Category {
    OfTheSystem,
    BesideOthers,
    InPlaceOfOthers,
}

thread_local! {
    static CATEGORY: Cell<Category> = const { Cell::new(Category::OfTheSystem) };
}

static TELL: Mutex<Option<TellNews>> = Mutex::new(None);

fn tell(news: News) {
    let tell = TELL.lock().unwrap_or_else(PoisonError::into_inner).clone();
    if let Some(tell) = tell {
        tell(news);
    }
}

fn session() -> Retained<AnyObject> {
    load_players();
    // SAFETY: the class has this method.
    unsafe { msg_send![class!(AVAudioSession), sharedInstance] }
}

fn become_one(category: Category) {
    let name: &CStr = match category {
        Category::OfTheSystem => return,
        Category::BesideOthers => c"AVAudioSessionCategoryAmbient",
        Category::InPlaceOfOthers => c"AVAudioSessionCategoryPlayback",
    };
    if CATEGORY.replace(category) != category {
        let session = session();
        let no_error: *mut *mut NSError = std::ptr::null_mut();
        // SAFETY: the session has this method, and the name is one of its categories.
        let _: Bool =
            unsafe { msg_send![&*session, setCategory: text_of_framework(name), error: no_error] };
    }
}

fn set_active(is_active: bool) -> bool {
    let options = if is_active { NO_OPTIONS } else { TELL_OTHERS };
    let no_error: *mut *mut NSError = std::ptr::null_mut();
    let session = session();
    // SAFETY: the session has this method.
    let is_done: Bool = unsafe {
        msg_send![&*session, setActive: is_active, withOptions: options, error: no_error]
    };
    is_done.as_bool()
}

pub(crate) fn ask(tell_news: TellNews) {
    *TELL.lock().unwrap_or_else(PoisonError::into_inner) = Some(tell_news);
    on_audio_thread(|| {
        static LISTENS: Once = Once::new();
        LISTENS.call_once(listen_to_system);
        become_one(Category::InPlaceOfOthers);
        tell(if set_active(true) {
            News::Granted
        } else {
            News::Stopped
        });
    });
}

pub(crate) fn leave() {
    on_audio_thread(|| {
        set_active(false);
        become_one(Category::BesideOthers);
    });
}

pub(super) fn be_heard_beside_others() {
    if CATEGORY.get() == Category::OfTheSystem {
        become_one(Category::BesideOthers);
    }
}

fn listen_to_system() {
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
                let is_active = set_active(true);
                tell(if is_active {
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
            CATEGORY.set(Category::OfTheSystem);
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
