//! The fonts of the system, and its fallback for a text.

use std::ffi::{CStr, CString};
use std::path::PathBuf;
use std::ptr::NonNull;

use aratu_fonts::{Design, FaceId, FontSource, Platform};

use crate::breaks::{line_breaks, word_breaks};

const DEFAULT_FAMILY: &CStr = c"sans-serif";
const MAX_WEIGHT: u16 = 1_000;

/// The fonts of Android for the text system.
pub const PLATFORM: Platform = Platform {
    find_fallback: Some(find_fallback),
    outline: None,
    paint: None,
    draw_symbol: None,
    measure_symbol: None,
    emoji_metrics: None,
    find_design: Some(find_design),
    weight_axis: None,
    installed_fonts: None,
    line_breaks: Some(line_breaks),
    word_breaks: Some(word_breaks),
    has_whole_pixel_rows: true,
    letter_gamma: Some(1.4),
};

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
    match_fonts(family, "a", weight, italic).into_iter().next()
}

fn find_fallback(text: &str, weight: u16, italic: bool, _size: Option<f32>) -> Vec<FontSource> {
    match_fonts(DEFAULT_FAMILY, text, weight, italic)
}

struct Matcher(NonNull<ndk_sys::AFontMatcher>);

impl Matcher {
    fn new(weight: u16, italic: bool) -> Option<Self> {
        // SAFETY: it has no arguments.
        let matcher = Self(NonNull::new(unsafe { ndk_sys::AFontMatcher_create() })?);
        let weight = weight.clamp(1, MAX_WEIGHT);
        // SAFETY: the matcher is alive, and the weight is in the range that it accepts.
        unsafe { ndk_sys::AFontMatcher_setStyle(matcher.0.as_ptr(), weight, italic) };
        let locales: Vec<String> = sys_locale::get_locales().collect();
        if let Ok(locales) = CString::new(locales.join(",")) {
            // SAFETY: the matcher is alive, and it copies the C string.
            unsafe { ndk_sys::AFontMatcher_setLocales(matcher.0.as_ptr(), locales.as_ptr()) };
        }
        Some(matcher)
    }

    fn first_font(&self, family: &CStr, text: &[u16]) -> (Option<Font>, usize) {
        let mut run = 0;
        let length = u32::try_from(text.len()).unwrap_or(u32::MAX);
        // SAFETY: the matcher is alive, `family` is a C string and `text` has `length` units.
        let font = unsafe {
            ndk_sys::AFontMatcher_match(
                self.0.as_ptr(),
                family.as_ptr(),
                text.as_ptr(),
                length,
                &raw mut run,
            )
        };
        (NonNull::new(font).map(Font), (run as usize).max(1))
    }
}

impl Drop for Matcher {
    fn drop(&mut self) {
        // SAFETY: this is the only reference to the matcher.
        unsafe { ndk_sys::AFontMatcher_destroy(self.0.as_ptr()) };
    }
}

struct Font(NonNull<ndk_sys::AFont>);

impl Font {
    fn source(&self) -> FontSource {
        let font = self.0.as_ptr();
        // SAFETY: the font is alive, and so is its path; the axis indices are below the count.
        unsafe {
            let path = CStr::from_ptr(ndk_sys::AFont_getFontFilePath(font));
            let index = ndk_sys::AFont_getCollectionIndex(font);
            let axis = |index: u32| {
                let tag = ndk_sys::AFont_getAxisTag(font, index);
                (tag.to_be_bytes(), ndk_sys::AFont_getAxisValue(font, index))
            };
            FontSource {
                file: PathBuf::from(path.to_string_lossy().as_ref()),
                face: FaceId::Index(u32::try_from(index).unwrap_or(0)),
                axes: (0..ndk_sys::AFont_getAxisCount(font) as u32)
                    .map(axis)
                    .collect(),
            }
        }
    }
}

impl Drop for Font {
    fn drop(&mut self) {
        // SAFETY: this is the only reference to the font.
        unsafe { ndk_sys::AFont_close(self.0.as_ptr()) };
    }
}

fn match_fonts(family: &CStr, text: &str, weight: u16, italic: bool) -> Vec<FontSource> {
    let Some(matcher) = Matcher::new(weight, italic) else {
        return Vec::new();
    };
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut rest = units.as_slice();
    let mut fonts = Vec::new();
    while !rest.is_empty() {
        let (font, run) = matcher.first_font(family, rest);
        if let Some(source) = font.map(|font| font.source())
            && !fonts.contains(&source)
        {
            fonts.push(source);
        }
        rest = rest.get(run..).unwrap_or_default();
    }
    fonts
}
