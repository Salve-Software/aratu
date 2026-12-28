//! The frameworks of the players, which are loaded with the first of them. Linked, they would be loaded as
//! each app that may play something starts.

use std::ffi::{CStr, c_char, c_void};
use std::sync::Once;

use aratu_system::load_system_framework;
use objc2_foundation::NSString;

const ANY_LIBRARY: *mut c_void = std::ptr::without_provenance_mut(-2_isize as usize);

unsafe extern "C" {
    fn dlsym(library: *mut c_void, name: *const c_char) -> *mut c_void;
}

pub(crate) fn load_players() {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| load_system_framework("AVFoundation"));
}

pub(super) fn load_controls() {
    static LOADED: Once = Once::new();
    LOADED.call_once(|| load_system_framework("MediaPlayer"));
}

// A name that is not there would be a mistake here, as all of them are older than the oldest system.
pub(super) fn text(name: &CStr) -> &'static NSString {
    // SAFETY: each name is that of a constant, which is a pointer to a text that is never freed.
    let text = unsafe {
        let place = dlsym(ANY_LIBRARY, name.as_ptr()).cast::<*const NSString>();
        place.as_ref().and_then(|text| text.as_ref())
    };
    text.unwrap_or_else(|| panic!("{name:?} is in no framework"))
}
