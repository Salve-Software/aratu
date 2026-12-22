//! The fonts Android falls back to for a text, in its own order and for the user's languages.

use std::ffi::{CStr, CString};
use std::path::PathBuf;

/// The family a text starts from, as the system's views have it.
const FAMILY: &CStr = c"sans-serif";

/// The files of the fonts the system draws a text with, each once, in the order needed.
pub fn covering(text: &str) -> Vec<PathBuf> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut files = Vec::new();
    // SAFETY: the matcher is made here, used only below, and destroyed at the end.
    let matcher = unsafe { ndk_sys::AFontMatcher_create() };
    if matcher.is_null() {
        return files;
    }
    let tags: Vec<String> = sys_locale::get_locales().collect();
    if let Ok(tags) = CString::new(tags.join(",")) {
        // SAFETY: the matcher is alive and the tags end in a zero byte; it copies them.
        unsafe { ndk_sys::AFontMatcher_setLocales(matcher, tags.as_ptr()) };
    }
    let mut at = 0;
    while at < units.len() {
        let rest = &units[at..];
        let mut run = 0;
        let length = u32::try_from(rest.len()).unwrap_or(u32::MAX);
        // SAFETY: the matcher is alive, the family ends in a zero byte, `rest` holds `length`
        // units or more, and `run` is a place to write one number.
        let font = unsafe {
            ndk_sys::AFontMatcher_match(matcher, FAMILY.as_ptr(), rest.as_ptr(), length, &mut run)
        };
        if !font.is_null() {
            // SAFETY: the font is alive until it is closed, and so is the path it gives.
            let path = unsafe { CStr::from_ptr(ndk_sys::AFont_getFontFilePath(font)) };
            let file = PathBuf::from(path.to_string_lossy().as_ref());
            if !files.contains(&file) {
                files.push(file);
            }
            // SAFETY: the font came from the matcher, and is closed once.
            unsafe { ndk_sys::AFont_close(font) };
        }
        at += (run as usize).max(1);
    }
    // SAFETY: the matcher was made above, and is destroyed once.
    unsafe { ndk_sys::AFontMatcher_destroy(matcher) };
    files
}
