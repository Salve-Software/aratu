//! `MPNowPlayingInfoCenter` and `MPRemoteCommandCenter`.

use std::cell::RefCell;
use std::ffi::CStr;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use aratu_system::text_of_framework;
use block2::RcBlock;
use objc2::rc::{Allocated, Retained};
use objc2::runtime::{AnyClass, AnyObject};
use objc2::{class, msg_send, sel};
use objc2_core_foundation::CGSize;
use objc2_foundation::{NSArray, NSData, NSMutableDictionary, NSNumber, NSString};

use super::framework::load_controls;
use crate::controls::{Doing, MediaButton, Shown, TellPress};

const IS_DONE: isize = 0;
const IS_PLAYING: usize = 1;
const IS_PAUSED: usize = 2;
const IS_STOPPED: usize = 3;
const IS_INTERRUPTED: usize = 4;
const STEP_IN_SECONDS: f64 = 15.0;
const SIDE_OF_ARTWORK: f64 = 600.0;
const BACKGROUND_MODES: &str = "UIBackgroundModes";

struct Artwork {
    file: Arc<[u8]>,
    shown: Option<Retained<AnyObject>>,
}

thread_local! {
    static BUTTONS: RefCell<Vec<(MediaButton, Retained<AnyObject>)>> =
        const { RefCell::new(Vec::new()) };
    static ARTWORK: RefCell<Option<Artwork>> = const { RefCell::new(None) };
}

static PRESSED: Mutex<Option<TellPress>> = Mutex::new(None);

fn pressed() -> MutexGuard<'static, Option<TellPress>> {
    PRESSED.lock().unwrap_or_else(PoisonError::into_inner)
}

pub(crate) fn may_go_on_out_of_sight() -> bool {
    if cfg!(target_os = "macos") {
        return true;
    }
    // SAFETY: the bundle has this method, and this value of the `Info.plist` is a list of texts.
    let modes: Option<Retained<NSArray<NSString>>> = unsafe {
        let bundle: Retained<AnyObject> = msg_send![class!(NSBundle), mainBundle];
        let key = NSString::from_str(BACKGROUND_MODES);
        msg_send![&*bundle, objectForInfoDictionaryKey: &*key]
    };
    modes.is_some_and(|modes| modes.iter().any(|mode| mode.to_string() == "audio"))
}

fn center() -> Retained<AnyObject> {
    load_controls();
    // SAFETY: the class has this method.
    unsafe { msg_send![class!(MPNowPlayingInfoCenter), defaultCenter] }
}

pub(crate) fn show(shown: &Shown, tell: TellPress) {
    *pressed() = Some(tell);
    let (center, information) = (center(), information_on(shown));
    let state = match shown.doing {
        Doing::Playing | Doing::Waiting => IS_PLAYING,
        Doing::Paused => IS_PAUSED,
        Doing::Interrupted => IS_INTERRUPTED,
    };
    // SAFETY: the center has these properties.
    unsafe {
        let _: () = msg_send![&*center, setNowPlayingInfo: &*information];
        let _: () = msg_send![&*center, setPlaybackState: state];
    }
    BUTTONS.with_borrow_mut(|buttons| {
        if buttons.is_empty() {
            *buttons = all_buttons();
        }
        for (button, command) in buttons {
            // SAFETY: a command has this property.
            let _: () = unsafe { msg_send![&**command, setEnabled: shown.has(*button)] };
        }
    });
}

pub(crate) fn hide() {
    *pressed() = None;
    let center = center();
    let nothing: Option<&AnyObject> = None;
    // SAFETY: as above, and there may be nothing to show.
    unsafe {
        let _: () = msg_send![&*center, setNowPlayingInfo: nothing];
        let _: () = msg_send![&*center, setPlaybackState: IS_STOPPED];
    }
    ARTWORK.take();
    BUTTONS.with_borrow(|buttons| {
        for (_, command) in buttons {
            // SAFETY: as above.
            let _: () = unsafe { msg_send![&**command, setEnabled: false] };
        }
    });
}

pub fn information_on(shown: &Shown) -> Retained<NSMutableDictionary<NSString, AnyObject>> {
    load_controls();
    let information = NSMutableDictionary::new();
    let set = |key: &CStr, value: &AnyObject| information.insert(text_of_framework(key), value);
    let what = &shown.what;
    let words = [
        (c"MPMediaItemPropertyTitle", &what.title),
        (c"MPMediaItemPropertyArtist", &what.artist),
        (c"MPMediaItemPropertyAlbumTitle", &what.album),
    ];
    for (key, words) in words {
        if !words.is_empty() {
            set(key, &NSString::from_str(words));
        }
    }
    let seconds = |time: Duration| NSNumber::new_f64(time.as_secs_f64());
    if let Some(duration) = shown.duration {
        set(c"MPMediaItemPropertyPlaybackDuration", &seconds(duration));
    }
    set(
        c"MPNowPlayingInfoPropertyElapsedPlaybackTime",
        &seconds(shown.position),
    );
    let speeds = [
        (c"MPNowPlayingInfoPropertyPlaybackRate", shown.rate()),
        (c"MPNowPlayingInfoPropertyDefaultPlaybackRate", shown.speed),
    ];
    for (key, speed) in speeds {
        set(key, &NSNumber::new_f64(f64::from(speed)));
    }
    if let Some(artwork) = shown.artwork.as_ref().and_then(artwork_of) {
        set(c"MPMediaItemPropertyArtwork", &artwork);
    }
    information
}

// The system would show another one anew, also if it is of the same file.
fn artwork_of(file: &Arc<[u8]>) -> Option<Retained<AnyObject>> {
    ARTWORK.with_borrow_mut(|artwork| {
        let same = artwork.take_if(|artwork| Arc::ptr_eq(&artwork.file, file));
        let artwork = artwork.insert(same.unwrap_or_else(|| Artwork {
            file: Arc::clone(file),
            shown: new_artwork(file),
        }));
        artwork.shown.clone()
    })
}

fn new_artwork(file: &[u8]) -> Option<Retained<AnyObject>> {
    let class = if cfg!(target_os = "macos") {
        c"NSImage"
    } else {
        c"UIImage"
    };
    let class = AnyClass::get(class)?;
    let size = CGSize {
        width: SIDE_OF_ARTWORK,
        height: SIDE_OF_ARTWORK,
    };
    // SAFETY: both classes have this initializer, and that of an artwork calls the block for its image.
    unsafe {
        let image: Allocated<AnyObject> = msg_send![class, alloc];
        let data = NSData::with_bytes(file);
        let image: Option<Retained<AnyObject>> = msg_send![image, initWithData: &*data];
        let image = image?;
        let give = RcBlock::new(move |_size: CGSize| Retained::autorelease_ptr(image.clone()));
        let artwork: Allocated<AnyObject> = msg_send![class!(MPMediaItemArtwork), alloc];
        msg_send![artwork, initWithBoundsSize: size, requestHandler: &*give]
    }
}

fn all_buttons() -> Vec<(MediaButton, Retained<AnyObject>)> {
    let buttons = [
        (sel!(playCommand), MediaButton::Play),
        (sel!(pauseCommand), MediaButton::Pause),
        (sel!(togglePlayPauseCommand), MediaButton::Toggle),
        (sel!(nextTrackCommand), MediaButton::Next),
        (sel!(previousTrackCommand), MediaButton::Previous),
        (sel!(skipForwardCommand), MediaButton::Forward),
        (sel!(skipBackwardCommand), MediaButton::Back),
        (
            sel!(changePlaybackPositionCommand),
            MediaButton::SeekTo(Duration::ZERO),
        ),
    ];
    // SAFETY: the class has this method.
    let center: Retained<AnyObject> =
        unsafe { msg_send![class!(MPRemoteCommandCenter), sharedCommandCenter] };
    let commands = buttons.map(|(property, button)| {
        // SAFETY: the center has each of these properties, and those that skip have a list of seconds.
        let command: Retained<AnyObject> = unsafe {
            let command: Retained<AnyObject> = msg_send![&*center, performSelector: property];
            if matches!(button, MediaButton::Forward | MediaButton::Back) {
                let steps = NSArray::from_retained_slice(&[NSNumber::new_f64(STEP_IN_SECONDS)]);
                let _: () = msg_send![&*command, setPreferredIntervals: &*steps];
            }
            command
        };
        hear_presses(&command, button);
        (button, command)
    });
    commands.into()
}

fn place_of(event: &AnyObject) -> Duration {
    // SAFETY: the event of this command has this property.
    let seconds: f64 = unsafe { msg_send![event, positionTime] };
    Duration::try_from_secs_f64(seconds).unwrap_or_default()
}

fn hear_presses(command: &AnyObject, button: MediaButton) {
    let hear = RcBlock::new(move |event: NonNull<AnyObject>| {
        let button = match button {
            // SAFETY: the command gives an event that lives as long as the call.
            MediaButton::SeekTo(_) => MediaButton::SeekTo(place_of(unsafe { event.as_ref() })),
            button => button,
        };
        let tell = pressed().clone();
        if let Some(tell) = tell {
            tell(button);
        }
        IS_DONE
    });
    // SAFETY: a command has this method, and keeps the block for as long as the app runs.
    let _: Retained<AnyObject> = unsafe { msg_send![command, addTargetWithHandler: &*hear] };
}
