//! What Core Text does for text: names the fonts it falls back to, and draws what only it reads.

use std::cell::RefCell;
use std::collections::HashMap;
use std::ffi::c_void;
use std::path::PathBuf;
use std::ptr::NonNull;

use aratu_fonts::{Design, FaceId, FontSource, PathCommand, Platform};
use aratu_scene::Image;
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{
    CFArray, CFDictionary, CFIndex, CFNumber, CFRange, CFRetained, CFString, CFType, CFURL,
    CGAffineTransform, CGFloat, CGPoint, CGRect,
};
use objc2_core_graphics::{
    CGBitmapContextCreate, CGColorSpace, CGContext, CGFont, CGImageAlphaInfo, CGImageByteOrderInfo,
    CGInterpolationQuality, CGPath, CGPathElement, CGPathElementType, kCGColorSpaceSRGB,
};

/// `kCTFontUIFontSystem` among Core Text's interface font kinds.
const SYSTEM_FONT: u32 = 2;
/// `kCTFontOrientationDefault`.
const DEFAULT_ORIENTATION: u32 = 0;
/// `kCTFontTraitItalic`.
const ITALIC: i32 = 1;
/// How heavy Core Text takes each weight to be, from 100 to 900.
const WEIGHTS: [f64; 9] = [-0.8, -0.6, -0.4, 0.0, 0.23, 0.3, 0.4, 0.56, 0.62];
/// Where Core Text sets San Francisco along its axis for each of those weights.
const STOPS: [f32; 9] = [
    30.925, 110.725, 274.315, 400.0, 510.0, 590.0, 700.0, 860.0, 1_000.0,
];
/// The most pixels a side of a color glyph may have: an emoji at 1,000 points on a 3x screen.
const LARGEST_SIDE: f64 = 4096.0;
/// What the names of the system's fonts with emoji have in them.
const EMOJI: &str = "AppleColorEmoji";
/// The size outlines are asked for at, for them to be as fine as fonts have them.
const FINE: f32 = 2048.0;

/// What the text system asks of an Apple system.
pub const PLATFORM: Platform = Platform {
    locate: Some(locate),
    outline: Some(outline),
    paint: Some(paint),
    emoji: Some(emoji),
    designed: Some(designed),
    weigh: Some(weigh),
    installed: None,
};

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
    fn CTFontCopyFontDescriptor(font: &CFType) -> NonNull<CFType>;
    fn CTFontCopyVariation(font: &CFType) -> Option<NonNull<CFDictionary>>;
    fn CTFontDescriptorCopyAttribute(
        descriptor: &CFType,
        attribute: &CFString,
    ) -> Option<NonNull<CFType>>;
    fn CTFontDescriptorCreateCopyWithAttributes(
        descriptor: &CFType,
        attributes: &CFDictionary,
    ) -> Option<NonNull<CFType>>;
    fn CTFontManagerCreateFontDescriptorsFromURL(url: &CFURL) -> Option<NonNull<CFArray>>;
    fn CTFontCreateWithFontDescriptor(
        descriptor: &CFType,
        size: CGFloat,
        matrix: *const CGAffineTransform,
    ) -> Option<NonNull<CFType>>;
    fn CTFontCopyGraphicsFont(
        font: &CFType,
        attributes: *mut *const CFType,
    ) -> Option<NonNull<CGFont>>;
    fn CTFontCreateWithGraphicsFont(
        font: &CGFont,
        size: CGFloat,
        matrix: *const CGAffineTransform,
        attributes: *const CFType,
    ) -> Option<NonNull<CFType>>;
    fn CTFontCreatePathForGlyph(
        font: &CFType,
        glyph: u16,
        matrix: *const CGAffineTransform,
    ) -> Option<NonNull<CGPath>>;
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
    static kCTFontNameAttribute: &'static CFString;
    static kCTFontTraitsAttribute: &'static CFString;
    static kCTFontVariationAttribute: &'static CFString;
    static kCTFontWeightTrait: &'static CFString;
    static kCTFontSymbolicTrait: &'static CFString;
}

#[cfg(target_os = "macos")]
#[link(name = "AppKit", kind = "framework")]
unsafe extern "C" {
    #[link_name = "NSFontDescriptorSystemDesignMonospaced"]
    static MONOSPACED: &'static CFString;
    #[link_name = "NSFontDescriptorSystemDesignSerif"]
    static SERIF: &'static CFString;
    #[link_name = "NSFontDescriptorSystemDesignRounded"]
    static ROUNDED: &'static CFString;
}

#[cfg(not(target_os = "macos"))]
#[link(name = "UIKit", kind = "framework")]
unsafe extern "C" {
    #[link_name = "UIFontDescriptorSystemDesignMonospaced"]
    static MONOSPACED: &'static CFString;
    #[link_name = "UIFontDescriptorSystemDesignSerif"]
    static SERIF: &'static CFString;
    #[link_name = "UIFontDescriptorSystemDesignRounded"]
    static ROUNDED: &'static CFString;
}

/// A file, which font of it, the bits of where along its axes and those of a size in pixels.
type Opened = (PathBuf, FaceId, Vec<([u8; 4], u32)>, u32);

thread_local! {
    /// The fonts glyphs are drawn with, as opening one reads a very large file.
    static FONTS: RefCell<HashMap<Opened, Option<CFRetained<CFType>>>> = RefCell::default();
}

/// Does something with the font a source names at a size in pixels, opened the first time.
fn with_font<T>(
    source: &FontSource,
    size: f32,
    done: impl FnOnce(&CFType) -> Option<T>,
) -> Option<T> {
    let axes = source.axes.iter().map(|(tag, at)| (*tag, at.to_bits()));
    let (file, which) = (source.file.clone(), source.which.clone());
    FONTS.with_borrow_mut(|fonts| {
        let font = fonts
            .entry((file, which, axes.collect(), size.to_bits()))
            .or_insert_with(|| open(source, size));
        done(font.as_ref()?)
    })
}

fn open(source: &FontSource, size: f32) -> Option<CFRetained<CFType>> {
    let url = CFURL::from_file_path(&source.file)?;
    // SAFETY: the URL is valid for the call.
    let descriptors = unsafe { CTFontManagerCreateFontDescriptorsFromURL(&url) }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    let descriptors = unsafe { CFRetained::from_raw(descriptors) };
    let at = |index: CFIndex| {
        // SAFETY: the index is in bounds, and the array holds font descriptors, which are Core
        // Foundation objects it keeps alive while the reference lives.
        unsafe { &*descriptors.value_at_index(index).cast::<CFType>() }
    };
    let index = match &source.which {
        FaceId::Index(index) => CFIndex::try_from(*index).ok()?,
        FaceId::Name(name) => (0..descriptors.count()).find(|index| {
            // SAFETY: the descriptor is valid and the attribute key is a Core Text constant.
            let own = unsafe { CTFontDescriptorCopyAttribute(at(*index), kCTFontNameAttribute) };
            own.and_then(text).as_ref() == Some(name)
        })?,
    };
    if index >= descriptors.count() {
        return None;
    }
    let axes = source.axes.iter();
    let numbers = axes.map(|(tag, at)| {
        let tag = i64::from(u32::from_be_bytes(*tag));
        (CFNumber::new_i64(tag), CFNumber::new_f64(f64::from(*at)))
    });
    let (tags, places): (Vec<_>, Vec<_>) = numbers.unzip();
    let [tags, places] = [&tags, &places].map(|of| of.iter().map(|one| &**one).collect::<Vec<_>>());
    let variation = CFDictionary::from_slices(&tags, &places);
    // SAFETY: the attribute key is a Core Text constant, and takes numbers by the tag of an axis.
    let descriptor = unsafe { with_attribute(at(index), kCTFontVariationAttribute, variation) }?;
    font_of(&descriptor, size)
}

/// A copy of a descriptor with an attribute that is a dictionary.
///
/// # Safety
/// `key` has to be a Core Text attribute that takes what the dictionary holds.
unsafe fn with_attribute<K, V>(
    descriptor: &CFType,
    key: &CFString,
    value: CFRetained<CFDictionary<K, V>>,
) -> Option<CFRetained<CFType>> {
    let attributes = CFDictionary::from_slices(&[key], &[value.as_opaque()]);
    // SAFETY: both objects are valid for the call, and the caller answers for the attribute.
    let copy =
        unsafe { CTFontDescriptorCreateCopyWithAttributes(descriptor, attributes.as_opaque()) };
    // SAFETY: a Core Text `Create` function returns its result retained once.
    copy.map(|copy| unsafe { CFRetained::from_raw(copy) })
}

fn font_of(descriptor: &CFType, size: f32) -> Option<CFRetained<CFType>> {
    // SAFETY: the descriptor is valid for the call, and a null matrix is the identity.
    let font = unsafe {
        CTFontCreateWithFontDescriptor(descriptor, CGFloat::from(size), std::ptr::null())
    }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    Some(unsafe { CFRetained::from_raw(font) })
}

/// The text of an attribute that was copied, which this takes.
fn text(copied: NonNull<CFType>) -> Option<String> {
    // SAFETY: a Core Text `Copy` function returns its result retained once.
    let copied = unsafe { CFRetained::from_raw(copied) };
    copied.downcast_ref::<CFString>().map(ToString::to_string)
}

/// Tells the outline of a glyph, for fonts whose outlines only Core Text reads.
fn outline(source: &FontSource, glyph: u16, each: &mut dyn FnMut(PathCommand)) -> bool {
    let told = with_font(source, FINE, |font| {
        // SAFETY: the font is valid for the call, and a null matrix is the identity.
        let path = unsafe { CTFontCreatePathForGlyph(font, glyph, std::ptr::null()) }?;
        // SAFETY: a Core Text `Create` function returns its result retained once.
        let path = unsafe { CFRetained::from_raw(path) };
        let mut each: &mut dyn FnMut(PathCommand) = each;
        let info = (&raw mut each).cast::<c_void>();
        // SAFETY: `info` is what `step` takes it for, and outlives the call, which is over once
        // every element was gone through.
        unsafe { CGPath::apply(Some(&path), info, Some(step)) };
        Some(())
    });
    told.is_some()
}

/// Passes an element of a path on as a step, in ems.
unsafe extern "C-unwind" fn step(info: *mut c_void, element: NonNull<CGPathElement>) {
    // SAFETY: `outline` passes a pointer to a closure that lives while the path is gone through.
    let each = unsafe { &mut *info.cast::<&mut dyn FnMut(PathCommand)>() };
    // SAFETY: the element is valid during the call.
    let element = unsafe { element.as_ref() };
    let point = |at: usize| {
        // SAFETY: each kind of element has as many points as are asked for below.
        let point = unsafe { *element.points.as_ptr().add(at) };
        [point.x, point.y].map(|side| side as f32 / FINE)
    };
    each(match element.r#type {
        CGPathElementType::MoveToPoint => PathCommand::Move(point(0)),
        CGPathElementType::AddLineToPoint => PathCommand::Line(point(0)),
        CGPathElementType::AddQuadCurveToPoint => PathCommand::Quad([point(0), point(1)]),
        CGPathElementType::AddCurveToPoint => PathCommand::Cubic([point(0), point(1), point(2)]),
        _ => PathCommand::Close,
    });
}

/// A weight along the axis of San Francisco, between two of its stops when it is none of them.
fn weigh(weight: u16) -> f32 {
    let last = STOPS.len() - 1;
    let at = (f32::from(weight) / 100.0 - 1.0).clamp(0.0, last as f32);
    let (before, after) = (STOPS[at as usize], STOPS[(at as usize + 1).min(last)]);
    before + (after - before) * at.fract()
}

/// How large Core Text draws Apple's emoji in text of a size, and how far under its baseline.
fn emoji(size: f32) -> [f32; 2] {
    let [drawn, sunk] = match size {
        ..=16.0 => [1.25 * size, size / 4.0],
        ..24.0 => [12.0 + size / 2.0, 6.0 - size / 8.0],
        _ => [size, size / 8.0],
    };
    let further = if cfg!(target_os = "ios") {
        size / 40.0
    } else {
        0.0
    };
    [drawn, sunk + further]
}

/// Draws a color glyph as the system does, with its left and top edges from the pen.
fn paint(source: &FontSource, glyph: u16, size: f32) -> Option<(Image, [i32; 2])> {
    let is_emoji = matches!(&source.which, FaceId::Name(name) if name.contains(EMOJI));
    with_font(source, size, |font| draw(font, glyph, is_emoji))
}

/// An emoji stands on the pen, wherever the font has it: only iOS lowers it for a font of a file.
fn draw(font: &CFType, glyph: u16, is_emoji: bool) -> Option<(Image, [i32; 2])> {
    let mut bounds = CGRect::default();
    // SAFETY: the pointers are to one glyph and one rectangle, the count passed.
    unsafe { CTFontGetBoundingRectsForGlyphs(font, DEFAULT_ORIENTATION, &glyph, &mut bounds, 1) };
    let stands = match is_emoji {
        true => std::mem::take(&mut bounds.origin),
        false => CGPoint::default(),
    };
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
        x: -left - stands.x,
        y: -bottom - stands.y,
    };
    // SAFETY: the pointers are to one glyph and one position, the count passed.
    unsafe { CTFontDrawGlyphs(font, &glyph, &pen, 1, &context) };
    drop(context);
    let image = Image::new(columns as u32, rows as u32, texels)?;
    Some((image, [left as i32, top as i32]))
}

/// The fonts Core Text falls back to for a text in a weight, each once, in the order needed.
fn locate(text: &str, weight: u16, italic: bool, size: Option<f32>) -> Vec<FontSource> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut found = Vec::new();
    let Some(system) = system_font(weight, italic, size.unwrap_or(0.0)) else {
        return found;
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
        if let Some(source) = source_of(&fallback)
            && !found.contains(&source)
        {
            found.push(source);
        }
        at += run.max(1);
    }
    found
}

/// The interface font of the system in a weight, upright or italic, at a size or at its own for 0.
fn system_font(weight: u16, italic: bool, size: f32) -> Option<CFRetained<CFType>> {
    let points = CGFloat::from(size);
    // SAFETY: no language is passed, which asks for the user's; the result is retained once.
    let font = unsafe { CTFontCreateUIFontForLanguage(SYSTEM_FONT, points, std::ptr::null()) }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    let font = unsafe { CFRetained::from_raw(font) };
    if weight == 400 && !italic {
        return Some(font);
    }
    let step = (usize::from(weight) + 50) / 100;
    let weight = CFNumber::new_f64(WEIGHTS[step.clamp(1, WEIGHTS.len()) - 1]);
    let slant = CFNumber::new_i32(if italic { ITALIC } else { 0 });
    // SAFETY: the keys are Core Text constants, and take numbers.
    let keys = unsafe { [kCTFontWeightTrait, kCTFontSymbolicTrait] };
    let traits = CFDictionary::from_slices(&keys, &[&*weight, &*slant]);
    // SAFETY: the font is valid for the call, whose result is retained once.
    let descriptor = unsafe { CFRetained::from_raw(CTFontCopyFontDescriptor(&font)) };
    // SAFETY: the attribute key is a Core Text constant, and takes a dictionary of traits.
    let descriptor = unsafe { with_attribute(&descriptor, kCTFontTraitsAttribute, traits) }?;
    font_of(&descriptor, size)
}

/// The system's font of a design, which a descriptor of the interface font is asked for.
fn designed(design: Design, weight: u16, italic: bool, size: Option<f32>) -> Option<FontSource> {
    let size = size.unwrap_or(0.0);
    let system = system_font(weight, italic, size)?;
    // SAFETY: these are constants of AppKit and of UIKit, which are strings.
    let design = unsafe {
        match design {
            Design::Monospaced => MONOSPACED,
            Design::Serif => SERIF,
            Design::Rounded => ROUNDED,
        }
    };
    // SAFETY: the font is valid for the call, whose result is retained once.
    let descriptor = unsafe { CFRetained::from_raw(CTFontCopyFontDescriptor(&system)) };
    let descriptor: &CFType = &descriptor;
    let (descriptor, design) = (
        (&raw const *descriptor).cast::<AnyObject>(),
        (&raw const *design).cast::<AnyObject>(),
    );
    // SAFETY: a descriptor of Core Text is one of AppKit and of UIKit, as a Core Foundation string
    // is one of Foundation's, and both have this method since macOS 10.15 and iOS 13.
    let designed: Option<Retained<AnyObject>> =
        unsafe { msg_send![descriptor, fontDescriptorWithDesign: design] };
    let designed = designed?;
    // SAFETY: as above, the other way around; the descriptor outlives the call.
    let designed = unsafe { &*(&raw const *designed).cast::<CFType>() };
    let font = font_of(designed, size)?;
    source_of(&font).or_else(|| source_of(&*of_graphics(&font)?))
}

/// A font made of the one of Core Graphics below another, which tells its file when that does not.
fn of_graphics(font: &CFType) -> Option<CFRetained<CFType>> {
    // SAFETY: the font is valid for the call, which is not asked for attributes.
    let graphics = unsafe { CTFontCopyGraphicsFont(font, std::ptr::null_mut()) }?;
    // SAFETY: a Core Text `Copy` function returns its result retained once.
    let graphics = unsafe { CFRetained::from_raw(graphics) };
    // SAFETY: the font is valid for the call, a null matrix is the identity, and no attributes ask
    // for those of the font.
    let font = unsafe {
        CTFontCreateWithGraphicsFont(&graphics, 0.0, std::ptr::null(), std::ptr::null())
    }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    Some(unsafe { CFRetained::from_raw(font) })
}

/// Writes each UTF-16 unit's glyph: 0 for none, and after a surrogate pair's first unit.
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

/// The file of a font, which of it by its PostScript name, and where along its axes.
fn source_of(font: &CFType) -> Option<FontSource> {
    // SAFETY: the font is valid and the attribute keys are Core Text constants.
    let (url, name, variation) = unsafe {
        let url = CTFontCopyAttribute(font, kCTFontURLAttribute)?;
        let name = CTFontCopyAttribute(font, kCTFontNameAttribute);
        (url, name, CTFontCopyVariation(font))
    };
    // SAFETY: a Core Text `Copy` function returns its result retained once.
    let url = unsafe { CFRetained::from_raw(url) };
    // SAFETY: as above, and the dictionary has numbers by the numbers of the axes' tags.
    let variation = variation.map(|axes| unsafe {
        CFRetained::from_raw(axes.cast::<CFDictionary<CFNumber, CFNumber>>())
    });
    let axes = variation.map(|variation| {
        let (tags, places) = variation.to_vecs();
        let axis = |(tag, at): (CFRetained<CFNumber>, CFRetained<CFNumber>)| {
            let tag = u32::try_from(tag.as_i64()?).ok()?;
            Some((tag.to_be_bytes(), at.as_f64()? as f32))
        };
        tags.into_iter().zip(places).filter_map(axis).collect()
    });
    Some(FontSource {
        file: url.downcast_ref::<CFURL>()?.to_file_path()?,
        which: FaceId::Name(name.and_then(text)?),
        axes: axes.unwrap_or_default(),
    })
}

fn is_low_surrogate(unit: u16) -> bool {
    (0xDC00..0xE000).contains(&unit)
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    fn name(file: &Path) -> &str {
        file.file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("")
    }

    #[test]
    fn latin_needs_no_other_font() {
        assert!(locate("Hello, world", 400, false, None).is_empty());
        assert!(locate("Hello, world", 700, true, Some(34.0)).is_empty());
    }

    #[test]
    fn an_emoji_brings_the_emoji_font_alone() {
        let found = locate("Party 🎉🎉 now", 400, false, None);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(name(&found[0].file).contains("Emoji"), "{found:?}");
    }

    #[test]
    fn a_color_glyph_is_drawn_premultiplied_where_it_sits() {
        let source = &locate("🎉", 400, false, None)[0];
        let units: Vec<u16> = "🎉".encode_utf16().collect();
        let mut drawn = vec![0; units.len()];
        with_font(source, 32.0, |font| {
            glyphs(font, &units, &mut drawn);
            Some(())
        });

        let (image, [left, top]) = paint(source, drawn[0], 32.0).expect("the emoji's picture");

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
        let found = locate("日本 and مرحبا", 400, false, None);
        assert_eq!(found.len(), 2, "{found:?}");
    }

    #[test]
    fn a_heavier_text_brings_a_heavier_font() {
        let [regular, bold] = [400, 700].map(|weight| locate("שלום", weight, false, None));
        assert_eq!(regular.len(), 1);
        assert_ne!(regular, bold);
    }

    #[test]
    fn a_design_has_weights_and_slants_of_its_own() {
        for (design, slants) in [
            (Design::Monospaced, true),
            (Design::Serif, true),
            (Design::Rounded, false),
        ] {
            let of = |weight, italic| designed(design, weight, italic, Some(17.0)).expect("a font");
            let [regular, bold, slanted] = [of(400, false), of(700, false), of(700, true)];
            assert_eq!(regular.file, bold.file);
            assert_ne!(regular.axes, bold.axes, "{design:?}");
            assert_eq!(slanted.file != bold.file, slants, "{design:?}");
        }
    }

    #[test]
    fn an_outline_is_told_in_ems_whatever_its_font_keeps_it_as() {
        let source = &locate("漢", 400, false, Some(34.0))[0];
        let mut drawn = [0];
        with_font(source, 32.0, |font| {
            glyphs(font, &['漢' as u16], &mut drawn);
            Some(())
        });
        let (mut starts, mut ends) = (0, 0);
        let mut within = true;
        let told = outline(source, drawn[0], &mut |step| {
            let points = match step {
                PathCommand::Move(point) => {
                    starts += 1;
                    vec![point]
                }
                PathCommand::Line(point) => vec![point],
                PathCommand::Quad(points) => points.to_vec(),
                PathCommand::Cubic(points) => points.to_vec(),
                PathCommand::Close => {
                    ends += 1;
                    Vec::new()
                }
            };
            let mut sides = points.iter().flatten();
            within &= sides.all(|side| (-0.5..1.5).contains(side));
        });
        assert!(told && within);
        assert!(starts > 1 && starts == ends, "{starts} and {ends}");
    }
}
