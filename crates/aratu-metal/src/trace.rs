//! What the app does, told to Instruments as points of interest when `ARATU_TRACE` is set.

use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

/// `OS_SIGNPOST_INTERVAL_BEGIN` and `OS_SIGNPOST_INTERVAL_END`.
const BEGIN: u8 = 1;
const END: u8 = 2;
/// `OS_SIGNPOST_ID_EXCLUSIVE`: intervals of a name never overlap on a thread but nest.
const EXCLUSIVE: u64 = 0xEEEE_B0B5_B2B2_EEEE;

unsafe extern "C" {
    fn os_log_create(subsystem: *const c_char, category: *const c_char) -> *mut c_void;
    fn os_signpost_enabled(log: *mut c_void) -> bool;
    fn _os_signpost_emit_with_name_impl(
        dso: *const c_void,
        log: *mut c_void,
        kind: u8,
        id: u64,
        name: *const c_char,
        format: *const c_char,
        arguments: *mut u8,
        size: u32,
    );
    #[link_name = "__dso_handle"]
    static IMAGE: c_void;
}

/// The log the parts go to, in the category Instruments shows as points of interest.
struct Log(*mut c_void);

// SAFETY: an `os_log_t` is made once and used from any thread, as the system's logging is.
unsafe impl Send for Log {}
// SAFETY: as above; nothing in it is ever written after it is made.
unsafe impl Sync for Log {}

/// The log, if the environment asks for the parts.
fn log() -> Option<*mut c_void> {
    static LOG: OnceLock<Option<Log>> = OnceLock::new();
    // SAFETY: both are C strings, and `os_log_create` returns a log that is never released.
    let made =
        || Log(unsafe { os_log_create(c"dev.aratu".as_ptr(), c"PointsOfInterest".as_ptr()) });
    let asked = || std::env::var_os("ARATU_TRACE").map(|_| made());
    LOG.get_or_init(asked).as_ref().map(|log| log.0)
}

fn emit(log: *mut c_void, kind: u8, name: &'static CStr) {
    let mut arguments = [0_u8; 2];
    // SAFETY: what `os_signpost_interval_begin` and `_end` pass with no arguments: this image,
    // a log, the kind, an id, a name and a format that live as long as the program, and the two
    // bytes that say there is nothing more.
    unsafe {
        _os_signpost_emit_with_name_impl(
            &raw const IMAGE,
            log,
            kind,
            EXCLUSIVE,
            name.as_ptr(),
            c"".as_ptr(),
            arguments.as_mut_ptr(),
            2,
        );
    }
}

/// Begins a part of what this thread does; `false`, and nothing told, unless asked for.
pub fn begin(name: &'static CStr) -> bool {
    let Some(log) = log() else {
        return false;
    };
    // SAFETY: the log was made by `os_log_create`.
    let on = unsafe { os_signpost_enabled(log) };
    if on {
        emit(log, BEGIN, name);
    }
    on
}

/// Ends the part of this name this thread began last.
pub fn end(name: &'static CStr) {
    if let Some(log) = log() {
        emit(log, END, name);
    }
}
