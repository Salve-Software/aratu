//! Signposts for Instruments, enabled by the `ARATU_TRACE` environment variable.

use std::ffi::{CStr, c_char, c_void};
use std::sync::OnceLock;

const BEGIN: u8 = 1;
const END: u8 = 2;
// `OS_SIGNPOST_ID_EXCLUSIVE`: intervals of the same name nest and never overlap on a thread.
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

struct Log(*mut c_void);

// SAFETY: an `os_log_t` is made once and used from any thread, as the system's logging is.
unsafe impl Send for Log {}
// SAFETY: as above; nothing in it is ever written after it is made.
unsafe impl Sync for Log {}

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
    // SAFETY: these are the arguments the `os_signpost` macros pass, and the strings are static.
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

/// Begins an interval on this thread; returns `false` when tracing is off.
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

/// Ends the last interval of this name on this thread.
pub fn end(name: &'static CStr) {
    if let Some(log) = log() {
        emit(log, END, name);
    }
}
