//! Asks Core Text which installed fonts draw what the system font does not, so a text system
//! can load those files alone instead of every font on the system.

use std::path::PathBuf;
use std::ptr::NonNull;

use objc2_core_foundation::{CFIndex, CFRange, CFRetained, CFString, CFType, CFURL, CGFloat};

/// `kCTFontUIFontSystem` among Core Text's interface font kinds.
const SYSTEM_FONT: u32 = 2;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontCreateUIFontForLanguage(
        kind: u32,
        size: CGFloat,
        language: *const CFString,
    ) -> Option<NonNull<CFType>>;
    fn CTFontCreateForString(
        current: &CFType,
        string: &CFString,
        range: CFRange,
    ) -> Option<NonNull<CFType>>;
    fn CTFontGetGlyphsForCharacters(
        font: &CFType,
        characters: *const u16,
        glyphs: *mut u16,
        count: CFIndex,
    ) -> bool;
    fn CTFontCopyAttribute(font: &CFType, attribute: &CFString) -> Option<NonNull<CFType>>;
    static kCTFontURLAttribute: &'static CFString;
}

/// The files of the fonts Core Text falls back to for the parts of `text` the system font has
/// no glyph for, each once, in the order the text needs them.
pub fn covering(text: &str) -> Vec<PathBuf> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut files = Vec::new();
    let Some(system) = system_font() else {
        return files;
    };
    let mut drawn = vec![0_u16; units.len()];
    glyphs(&system, &units, &mut drawn);
    let string = CFString::from_str(text);
    let mut at = 0;
    while at < units.len() {
        if drawn[at] != 0 || is_low_surrogate(units[at]) {
            at += 1;
            continue;
        }
        let range = CFRange {
            location: at as CFIndex,
            length: (units.len() - at) as CFIndex,
        };
        // SAFETY: both objects are valid for the call, and the range lies within the string,
        // which has one UTF-16 unit per entry of `units`.
        let fallback = unsafe { CTFontCreateForString(&system, &string, range) };
        // SAFETY: a Core Text `Create` function returns its result retained once.
        let Some(fallback) = fallback.map(|font| unsafe { CFRetained::from_raw(font) }) else {
            at += 1;
            continue;
        };
        let mut covered = vec![0_u16; units.len() - at];
        glyphs(&fallback, &units[at..], &mut covered);
        let run = covered
            .iter()
            .zip(&units[at..])
            .take_while(|(glyph, unit)| **glyph != 0 || is_low_surrogate(**unit))
            .count();
        if let Some(file) = file_of(&fallback)
            && !files.contains(&file)
        {
            files.push(file);
        }
        at += run.max(1);
    }
    files
}

fn system_font() -> Option<CFRetained<CFType>> {
    // SAFETY: no language is passed, which asks for the user's; the result is retained once.
    let font = unsafe { CTFontCreateUIFontForLanguage(SYSTEM_FONT, 0.0, std::ptr::null()) }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    Some(unsafe { CFRetained::from_raw(font) })
}

/// Writes the glyph of each UTF-16 unit, 0 where the font has none and after a surrogate pair's
/// first unit.
fn glyphs(font: &CFType, units: &[u16], out: &mut [u16]) {
    debug_assert_eq!(units.len(), out.len());
    // SAFETY: both buffers hold `units.len()` entries, the count passed.
    unsafe {
        CTFontGetGlyphsForCharacters(
            font,
            units.as_ptr(),
            out.as_mut_ptr(),
            units.len() as CFIndex,
        )
    };
}

fn file_of(font: &CFType) -> Option<PathBuf> {
    // SAFETY: the font is valid and the attribute key is a Core Text constant.
    let url = unsafe { CTFontCopyAttribute(font, kCTFontURLAttribute) }?;
    // SAFETY: a Core Text `Copy` function returns its result retained once.
    let url = unsafe { CFRetained::from_raw(url) };
    url.downcast_ref::<CFURL>()?.to_file_path()
}

fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..0xE000).contains(&unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn latin_needs_no_other_font() {
        assert!(covering("Hello, world").is_empty());
    }

    #[test]
    fn an_emoji_brings_the_emoji_font_alone() {
        let files = covering("Party 🎉🎉 now");
        assert_eq!(files.len(), 1, "{files:?}");
        let name = files[0]
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("");
        assert!(name.contains("Emoji"), "{files:?}");
    }

    #[test]
    fn two_scripts_bring_a_font_each() {
        let files = covering("日本 and مرحبا");
        assert_eq!(files.len(), 2, "{files:?}");
    }
}
