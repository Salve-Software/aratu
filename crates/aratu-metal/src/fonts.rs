//! Asks Core Text which installed fonts draw what the system font does not, so a text system
//! can load those files alone instead of every font on the system, and draws the color glyphs
//! only the system can read.

use std::cell::RefCell;
use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::ptr::NonNull;

use aratu_scene::Image;
use objc2_core_foundation::{
    CFArray, CFIndex, CFRange, CFRetained, CFString, CFType, CFURL, CGAffineTransform, CGFloat,
    CGPoint, CGRect,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGImageAlphaInfo, CGImageByteOrderInfo,
    CGInterpolationQuality, kCGColorSpaceSRGB,
};

/// `kCTFontUIFontSystem` among Core Text's interface font kinds.
const SYSTEM_FONT: u32 = 2;
/// `kCTFontOrientationDefault`.
const DEFAULT_ORIENTATION: u32 = 0;
/// The most pixels a side of a color glyph may have: an emoji at 1,000 points on a 3x screen.
const LARGEST_SIDE: f64 = 4096.0;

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
    fn CTFontManagerCreateFontDescriptorsFromURL(url: &CFURL) -> Option<NonNull<CFArray>>;
    fn CTFontCreateWithFontDescriptor(
        descriptor: &CFType,
        size: CGFloat,
        matrix: *const CGAffineTransform,
    ) -> Option<NonNull<CFType>>;
    fn CTFontGetBoundingRectsForGlyphs(
        font: &CFType,
        orientation: u32,
        glyphs: *const u16,
        rects: *mut CGRect,
        count: CFIndex,
    ) -> CGRect;
    fn CTFontDrawGlyphs(
        font: &CFType,
        glyphs: *const u16,
        positions: *const CGPoint,
        count: usize,
        context: &CGContext,
    );
    static kCTFontURLAttribute: &'static CFString;
}

/// A file, the face in it and the bits of a size in pixels.
type ColorFont = (PathBuf, u32, u32);

thread_local! {
    /// The fonts color glyphs are drawn with: opening one reads the tables of a file of over a
    /// hundred megabytes.
    static COLOR_FONTS: RefCell<HashMap<ColorFont, Option<CFRetained<CFType>>>> =
        RefCell::default();
}

/// Draws a color glyph as the system does, whatever format its font keeps it in: a premultiplied
/// image with the pixels from the pen to its left edge and from the baseline up to its top edge.
/// `None` when the glyph draws nothing.
pub fn draw_color_glyph(
    file: &Path,
    face: u32,
    glyph: u16,
    size: f32,
) -> Option<(Image, [i32; 2])> {
    COLOR_FONTS.with_borrow_mut(|fonts| {
        let font = fonts
            .entry((file.to_owned(), face, size.to_bits()))
            .or_insert_with(|| open(file, face, size))
            .as_ref()?;
        draw(font, glyph)
    })
}

fn open(file: &Path, face: u32, size: f32) -> Option<CFRetained<CFType>> {
    let url = CFURL::from_file_path(file)?;
    // SAFETY: the URL is valid for the call.
    let descriptors = unsafe { CTFontManagerCreateFontDescriptorsFromURL(&url) }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    let descriptors = unsafe { CFRetained::from_raw(descriptors) };
    let index = CFIndex::try_from(face).ok()?;
    if index >= descriptors.count() {
        return None;
    }
    // SAFETY: the index is in bounds, and the array holds font descriptors, which are Core
    // Foundation objects it keeps alive while the reference lives.
    let descriptor = unsafe { &*descriptors.value_at_index(index).cast::<CFType>() };
    // SAFETY: the descriptor is valid for the call, and a null matrix is the identity.
    let font = unsafe {
        CTFontCreateWithFontDescriptor(descriptor, CGFloat::from(size), std::ptr::null())
    }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    Some(unsafe { CFRetained::from_raw(font) })
}

fn draw(font: &CFType, glyph: u16) -> Option<(Image, [i32; 2])> {
    let mut bounds = CGRect::default();
    // SAFETY: the pointers are to one glyph and one rectangle, the count passed.
    unsafe { CTFontGetBoundingRectsForGlyphs(font, DEFAULT_ORIENTATION, &glyph, &mut bounds, 1) };
    let left = bounds.origin.x.floor();
    let bottom = bounds.origin.y.floor();
    let top = (bounds.origin.y + bounds.size.height).ceil();
    let (width, height) = (
        (bounds.origin.x + bounds.size.width).ceil() - left,
        top - bottom,
    );
    if !(1.0..=LARGEST_SIDE).contains(&width) || !(1.0..=LARGEST_SIDE).contains(&height) {
        return None;
    }
    let (columns, rows) = (width as usize, height as usize);
    let mut texels = vec![0_u8; columns * rows * 4];
    // SAFETY: the name is a Core Graphics constant.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let layout = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    // SAFETY: `texels` holds `rows` rows of `columns` four-byte texels and outlives the
    // context, which is released before `texels` is read.
    let context = unsafe {
        CGBitmapContextCreate(
            texels.as_mut_ptr().cast(),
            columns,
            rows,
            8,
            columns * 4,
            Some(&space),
            layout,
        )
    }?;
    CGContext::set_interpolation_quality(Some(&context), CGInterpolationQuality::High);
    let pen = CGPoint {
        x: -left,
        y: -bottom,
    };
    // SAFETY: the pointers are to one glyph and one position, the count passed.
    unsafe { CTFontDrawGlyphs(font, &glyph, &pen, 1, &context) };
    drop(context);
    let image = Image::new(columns as u32, rows as u32, texels)?;
    Some((image, [left as i32, top as i32]))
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
    fn a_color_glyph_is_drawn_premultiplied_where_it_sits() {
        let file = &covering("🎉")[0];
        let font = open(file, 0, 32.0).expect("the emoji font");
        let units: Vec<u16> = "🎉".encode_utf16().collect();
        let mut drawn = vec![0; units.len()];
        glyphs(&font, &units, &mut drawn);

        let (image, [left, top]) =
            draw_color_glyph(file, 0, drawn[0], 32.0).expect("the emoji's picture");

        assert!((28..=40).contains(&image.width()), "{} wide", image.width());
        assert!(
            (28..=40).contains(&image.height()),
            "{} tall",
            image.height()
        );
        assert!(
            (-4..=4).contains(&left) && (20..=36).contains(&top),
            "{left}, {top}"
        );
        let texels = image.pixels().chunks_exact(4);
        assert!(
            texels.clone().any(|texel| texel[3] == 255),
            "opaque in the middle"
        );
        assert!(
            texels
                .clone()
                .all(|texel| texel[..3].iter().all(|channel| *channel <= texel[3])),
            "premultiplied"
        );
        assert!(
            texels
                .clone()
                .any(|texel| texel[3] > 0 && (texel[0] != texel[1] || texel[1] != texel[2])),
            "in color"
        );
    }

    #[test]
    fn two_scripts_bring_a_font_each() {
        let files = covering("日本 and مرحبا");
        assert_eq!(files.len(), 2, "{files:?}");
    }
}
