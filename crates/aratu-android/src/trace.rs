//! Sections in the system trace, visible in Perfetto.

use std::ffi::CStr;

/// Begins a section on this thread. Returns `false`, without one, when no trace is recording.
pub fn begin(name: &'static CStr) -> bool {
    // SAFETY: it has no arguments.
    let is_recording = unsafe { ndk_sys::ATrace_isEnabled() };
    if is_recording {
        // SAFETY: the name is a C string.
        unsafe { ndk_sys::ATrace_beginSection(name.as_ptr()) };
    }
    is_recording
}

/// Ends the last section that began on this thread.
pub fn end() {
    // SAFETY: it has no arguments.
    unsafe { ndk_sys::ATrace_endSection() };
}
