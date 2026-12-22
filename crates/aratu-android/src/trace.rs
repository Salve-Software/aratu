//! What the app does, told to the system's tracer while it records, as Perfetto shows it.

use std::ffi::CStr;

/// Begins a part of what this thread does; `false`, and nothing told, while nothing records.
pub fn begin(name: &'static CStr) -> bool {
    // SAFETY: `ATrace_isEnabled` takes nothing and says whether the app's tag is recorded.
    let on = unsafe { ndk_sys::ATrace_isEnabled() };
    if on {
        // SAFETY: the name is a C string that lives as long as the program.
        unsafe { ndk_sys::ATrace_beginSection(name.as_ptr()) };
    }
    on
}

/// Ends the part this thread began last.
pub fn end() {
    // SAFETY: `ATrace_endSection` takes nothing and ends the section the thread began last.
    unsafe { ndk_sys::ATrace_endSection() };
}
