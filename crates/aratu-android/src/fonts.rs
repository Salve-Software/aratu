//! The fonts Android falls back to for a text, in its own order and for the user's languages.

use std::ffi::{CStr, CString};
use std::path::PathBuf;

use aratu_fonts::{Design, FaceId, FontSource, Platform};

/// The family a text starts from, as the system's views have it.
const FAMILY: &CStr = c"sans-serif";

/// What the text system asks of Android.
pub const PLATFORM: Platform = Platform {
    find_fallback: Some(find_fallback),
    outline: None,
    paint: None,
    emoji_metrics: None,
    find_design: Some(find_design),
    weight_axis: None,
    installed_fonts: None,
};

/// The first font of a family that Android has for a design; it has none with round ends.
fn find_design(
    design: Design,
    weight: u16,
    italic: bool,
    _size: Option<f32>,
) -> Option<FontSource> {
    let family = match design {
        Design::Monospaced => c"monospace",
        Design::Serif => c"serif",
        Design::Rounded => return None,
    };
    matched(family, "a", weight, italic).into_iter().next()
}

/// The fonts the system draws a text with in a weight, each once, in the order needed.
fn find_fallback(text: &str, weight: u16, italic: bool, _size: Option<f32>) -> Vec<FontSource> {
    matched(FAMILY, text, weight, italic)
}

/// The fonts a text starting from a family is drawn with, each once, in the order needed.
fn matched(family: &CStr, text: &str, weight: u16, italic: bool) -> Vec<FontSource> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut found = Vec::new();
    // SAFETY: the matcher is made here, used only below, and destroyed at the end.
    let matcher = unsafe { ndk_sys::AFontMatcher_create() };
    if matcher.is_null() {
        return found;
    }
    // SAFETY: the matcher is alive, and the system takes weights up to 1,000.
    unsafe { ndk_sys::AFontMatcher_setStyle(matcher, weight.clamp(1, 1_000), italic) };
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
            ndk_sys::AFontMatcher_match(matcher, family.as_ptr(), rest.as_ptr(), length, &mut run)
        };
        if !font.is_null() {
            // SAFETY: the font is alive until it is closed below.
            let source = unsafe { source_of(font) };
            if !found.contains(&source) {
                found.push(source);
            }
            // SAFETY: the font came from the matcher, and is closed once.
            unsafe { ndk_sys::AFont_close(font) };
        }
        at += (run as usize).max(1);
    }
    // SAFETY: the matcher was made above, and is destroyed once.
    unsafe { ndk_sys::AFontMatcher_destroy(matcher) };
    found
}

/// The file of a font, which one of it, and where along its axes.
///
/// # Safety
/// The font has to be alive during the call.
unsafe fn source_of(font: *const ndk_sys::AFont) -> FontSource {
    // SAFETY: the font is alive, and so is the path it gives until it is closed; the axes asked
    // for are the ones there are.
    unsafe {
        let path = CStr::from_ptr(ndk_sys::AFont_getFontFilePath(font));
        let index = ndk_sys::AFont_getCollectionIndex(font);
        let axes = 0..ndk_sys::AFont_getAxisCount(font) as u32;
        let axis = |at: u32| {
            let tag = ndk_sys::AFont_getAxisTag(font, at);
            (tag.to_be_bytes(), ndk_sys::AFont_getAxisValue(font, at))
        };
        FontSource {
            file: PathBuf::from(path.to_string_lossy().as_ref()),
            face: FaceId::Index(u32::try_from(index).unwrap_or(0)),
            axes: axes.map(axis).collect(),
        }
    }
}
