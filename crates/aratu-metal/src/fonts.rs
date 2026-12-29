//! Core Text: fallback fonts, color glyphs and the outlines only it can read.

mod opened;

use std::ffi::c_void;
use std::ptr::NonNull;

use aratu_fonts::{Design, FaceId, FontSource, PathCommand, Platform, Weights};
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

use self::opened::{keep, with_font};
use crate::breaks::{line_breaks, word_breaks};
use crate::symbols::{draw_symbol, measure_symbol};

const SYSTEM_FONT: u32 = 2;
const DEFAULT_ORIENTATION: u32 = 0;
const ITALIC_TRAIT: i32 = 1;
pub(crate) const TRAIT_WEIGHTS: [f64; 9] = [-0.8, -0.6, -0.4, 0.0, 0.23, 0.3, 0.4, 0.56, 0.62];
// Measured from the weight axis Core Text sets on San Francisco.
const AXIS_WEIGHTS: [f32; 9] = [
    30.925, 110.725, 274.315, 400.0, 510.0, 590.0, 700.0, 860.0, 1_000.0,
];
const MAX_SIDE: f64 = 4096.0;
// An iPhone says that an emoji is a ten thousandth of a pixel larger than it is.
const EXCESS_OF_AN_EMOJI: f64 = 0.001;
const EMOJI_FONT: &str = "AppleColorEmoji";
const OUTLINE_SIZE: f32 = 2048.0;

/// The text functions of Apple systems.
pub const PLATFORM: Platform = Platform {
    find_fallback: Some(find_fallback),
    outline: Some(glyph_outline),
    paint: Some(paint_glyph),
    draw_symbol: Some(draw_symbol),
    measure_symbol: Some(measure_symbol),
    emoji_metrics: Some(emoji_metrics),
    find_design: Some(find_design),
    weights: Some(&Weights {
        axis: weight_axis,
        heavier,
    }),
    installed_fonts: None,
    line_breaks: Some(line_breaks),
    word_breaks: Some(word_breaks),
    has_whole_pixel_rows: false,
    letter_gamma: None,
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
    fn CTFontDescriptorCreateWithAttributes(attributes: &CFDictionary) -> NonNull<CFType>;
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

fn descriptor_in_file(source: &FontSource) -> Option<CFRetained<CFType>> {
    let url = CFURL::from_file_path(&source.file)?;
    // SAFETY: the URL is valid for the call.
    let descriptors = unsafe { CTFontManagerCreateFontDescriptorsFromURL(&url) }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    let descriptors = unsafe { CFRetained::from_raw(descriptors) };
    let at = |index: CFIndex| {
        // SAFETY: the index is in bounds, and the array keeps its descriptors alive.
        unsafe { &*descriptors.value_at_index(index).cast::<CFType>() }
    };
    let index = match &source.face {
        FaceId::Index(index) => CFIndex::try_from(*index).ok()?,
        FaceId::Name(name) => (0..descriptors.count()).find(|index| {
            // SAFETY: the descriptor is valid and the attribute key is a Core Text constant.
            let own = unsafe { CTFontDescriptorCopyAttribute(at(*index), kCTFontNameAttribute) };
            own.and_then(take_string).as_ref() == Some(name)
        })?,
    };
    if index >= descriptors.count() {
        return None;
    }
    // SAFETY: the attribute key is a Core Text constant, and takes numbers by the tag of an axis.
    unsafe { with_attribute(at(index), kCTFontVariationAttribute, axes_of(source)) }
}

fn axes_of(source: &FontSource) -> CFRetained<CFDictionary<CFNumber, CFNumber>> {
    let axes = source.axes.iter();
    let numbers = axes.map(|(tag, at)| {
        let tag = i64::from(u32::from_be_bytes(*tag));
        (CFNumber::new_i64(tag), CFNumber::new_f64(f64::from(*at)))
    });
    let (tags, places): (Vec<_>, Vec<_>) = numbers.unzip();
    let [tags, places] = [&tags, &places].map(|of| of.iter().map(|one| &**one).collect::<Vec<_>>());
    CFDictionary::from_slices(&tags, &places)
}

// Core Text would choose another cut for another size by itself.
fn resized(font: &CFType, source: &FontSource, size: f32) -> Option<CFRetained<CFType>> {
    let axes = axes_of(source);
    // SAFETY: the attribute key is a Core Text constant, and takes numbers by the tag of an axis.
    let axes = unsafe {
        let attributes =
            CFDictionary::from_slices(&[kCTFontVariationAttribute], &[axes.as_opaque()]);
        CFRetained::from_raw(CTFontDescriptorCreateWithAttributes(attributes.as_opaque()))
    };
    from_graphics_font(font, size, Some(&axes))
}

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

fn font_from_descriptor(descriptor: &CFType, size: f32) -> Option<CFRetained<CFType>> {
    // SAFETY: the descriptor is valid for the call, and a null matrix is the identity.
    let font = unsafe {
        CTFontCreateWithFontDescriptor(descriptor, CGFloat::from(size), std::ptr::null())
    }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    Some(unsafe { CFRetained::from_raw(font) })
}

fn take_string(copied: NonNull<CFType>) -> Option<String> {
    // SAFETY: a Core Text `Copy` function returns its result retained once.
    let copied = unsafe { CFRetained::from_raw(copied) };
    copied.downcast_ref::<CFString>().map(ToString::to_string)
}

fn glyph_outline(source: &FontSource, glyph: u16, each: &mut dyn FnMut(PathCommand)) -> bool {
    let found = with_font(source, OUTLINE_SIZE, |font| {
        // SAFETY: the font is valid for the call, and a null matrix is the identity.
        let path = unsafe { CTFontCreatePathForGlyph(font, glyph, std::ptr::null()) }?;
        // SAFETY: a Core Text `Create` function returns its result retained once.
        let path = unsafe { CFRetained::from_raw(path) };
        let mut each: &mut dyn FnMut(PathCommand) = each;
        let info = (&raw mut each).cast::<c_void>();
        // SAFETY: `push_element` takes `info` as this pointer, only during the call.
        unsafe { CGPath::apply(Some(&path), info, Some(push_element)) };
        Some(())
    });
    found.is_some()
}

unsafe extern "C-unwind" fn push_element(info: *mut c_void, element: NonNull<CGPathElement>) {
    // SAFETY: `outline` passes a pointer to a closure that lives while the path is gone through.
    let each = unsafe { &mut *info.cast::<&mut dyn FnMut(PathCommand)>() };
    // SAFETY: the element is valid during the call.
    let element = unsafe { element.as_ref() };
    let point = |at: usize| {
        // SAFETY: each kind of element has as many points as are asked for below.
        let point = unsafe { *element.points.as_ptr().add(at) };
        [point.x, point.y].map(|side| side as f32 / OUTLINE_SIZE)
    };
    each(match element.r#type {
        CGPathElementType::MoveToPoint => PathCommand::Move(point(0)),
        CGPathElementType::AddLineToPoint => PathCommand::Line(point(0)),
        CGPathElementType::AddQuadCurveToPoint => PathCommand::Quad([point(0), point(1)]),
        CGPathElementType::AddCurveToPoint => PathCommand::Cubic([point(0), point(1), point(2)]),
        _ => PathCommand::Close,
    });
}

fn weight_axis(weight: u16) -> f32 {
    let last = AXIS_WEIGHTS.len() - 1;
    let at = (f32::from(weight) / 100.0 - 1.0).clamp(0.0, last as f32);
    let (before, after) = (
        AXIS_WEIGHTS[at as usize],
        AXIS_WEIGHTS[(at as usize + 1).min(last)],
    );
    before + (after - before) * at.fract()
}

// The weights that Core Text has for bold text, whatever is to be added.
fn heavier(weight: u16, added: i16) -> u16 {
    match weight {
        _ if added <= 0 => weight,
        ..350 => weight + 100,
        350..900 => (weight + 200).min(900),
        _ => weight,
    }
}

fn emoji_metrics(size: f32) -> [f32; 2] {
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

fn paint_glyph(source: &FontSource, glyph: u16, size: f32) -> Option<(Image, [i32; 2])> {
    with_font(source, size, |font| {
        draw_glyph(font, glyph, is_emoji(source))
    })
}

fn is_emoji(source: &FontSource) -> bool {
    matches!(&source.face, FaceId::Name(name) if name.contains(EMOJI_FONT))
}

fn draw_glyph(font: &CFType, glyph: u16, is_emoji: bool) -> Option<(Image, [i32; 2])> {
    let mut bounds = CGRect::default();
    // SAFETY: the pointers are to one glyph and one rectangle, the count passed.
    unsafe {
        CTFontGetBoundingRectsForGlyphs(
            font,
            DEFAULT_ORIENTATION,
            &raw const glyph,
            &raw mut bounds,
            1,
        )
    };
    let emoji_origin = if is_emoji {
        std::mem::take(&mut bounds.origin)
    } else {
        CGPoint::default()
    };
    let up_to = |edge: f64| (edge - EXCESS_OF_AN_EMOJI).ceil();
    let left = bounds.origin.x.floor();
    let bottom = bounds.origin.y.floor();
    let top = up_to(bounds.origin.y + bounds.size.height);
    let (width, height) = (
        up_to(bounds.origin.x + bounds.size.width) - left,
        top - bottom,
    );
    if !(1.0..=MAX_SIDE).contains(&width) || !(1.0..=MAX_SIDE).contains(&height) {
        return None;
    }
    let (columns, rows) = (width as usize, height as usize);
    let mut texels = vec![0_u8; columns * rows * 4];
    // SAFETY: the name is a Core Graphics constant.
    let space = CGColorSpace::with_name(Some(unsafe { kCGColorSpaceSRGB }))?;
    let layout = CGImageAlphaInfo::PremultipliedLast.0 | CGImageByteOrderInfo::Order32Big.0;
    // SAFETY: `texels` has room for `rows * columns` texels and outlives the context.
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
        x: -left - emoji_origin.x,
        y: -bottom - emoji_origin.y,
    };
    // SAFETY: the pointers are to one glyph and one position, the count passed.
    unsafe { CTFontDrawGlyphs(font, &raw const glyph, &raw const pen, 1, &context) };
    drop(context);
    let image = Image::new(columns as u32, rows as u32, texels)?;
    Some((image, [left as i32, top as i32]))
}

fn find_fallback(text: &str, weight: u16, italic: bool, size: Option<f32>) -> Vec<FontSource> {
    let units: Vec<u16> = text.encode_utf16().collect();
    let mut found = Vec::new();
    let Some(system) = system_font(weight, italic, size.unwrap_or(0.0)) else {
        return found;
    };
    let mut drawn = vec![0_u16; units.len()];
    map_to_glyphs(&system, &units, &mut drawn);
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
        // SAFETY: the range lies within the string, which has the UTF-16 units of `units`.
        let fallback = unsafe { CTFontCreateForString(&system, &string, range) };
        // SAFETY: a Core Text `Create` function returns its result retained once.
        let Some(fallback) = fallback.map(|font| unsafe { CFRetained::from_raw(font) }) else {
            at += 1;
            continue;
        };
        let mut covered = vec![0_u16; units.len() - at];
        map_to_glyphs(&fallback, &units[at..], &mut covered);
        let run = covered
            .iter()
            .zip(&units[at..])
            .take_while(|(glyph, unit)| **glyph != 0 || is_low_surrogate(**unit))
            .count();
        if let Some(source) = font_source(&fallback)
            && !found.contains(&source)
        {
            if !is_emoji(&source) {
                keep(&source, fallback);
            }
            found.push(source);
        }
        at += run.max(1);
    }
    found
}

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
    let weight = CFNumber::new_f64(TRAIT_WEIGHTS[step.clamp(1, TRAIT_WEIGHTS.len()) - 1]);
    let slant = CFNumber::new_i32(if italic { ITALIC_TRAIT } else { 0 });
    // SAFETY: the keys are Core Text constants, and take numbers.
    let keys = unsafe { [kCTFontWeightTrait, kCTFontSymbolicTrait] };
    let traits = CFDictionary::from_slices(&keys, &[&*weight, &*slant]);
    // SAFETY: the font is valid for the call, whose result is retained once.
    let descriptor = unsafe { CFRetained::from_raw(CTFontCopyFontDescriptor(&font)) };
    // SAFETY: the attribute key is a Core Text constant, and takes a dictionary of traits.
    let descriptor = unsafe { with_attribute(&descriptor, kCTFontTraitsAttribute, traits) }?;
    font_from_descriptor(&descriptor, size)
}

fn find_design(design: Design, weight: u16, italic: bool, size: Option<f32>) -> Option<FontSource> {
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
    // SAFETY: Core Text descriptors and strings are toll-free bridged to Objective-C.
    let designed: Option<Retained<AnyObject>> =
        unsafe { msg_send![descriptor, fontDescriptorWithDesign: design] };
    let designed = designed?;
    // SAFETY: as above, the other way around; the descriptor outlives the call.
    let designed = unsafe { &*(&raw const *designed).cast::<CFType>() };
    let font = font_from_descriptor(designed, size)?;
    font_source(&font).or_else(|| font_source(&*from_graphics_font(&font, 0.0, None)?))
}

fn from_graphics_font(
    font: &CFType,
    size: f32,
    attributes: Option<&CFType>,
) -> Option<CFRetained<CFType>> {
    // SAFETY: the font is valid for the call, which is not asked for attributes.
    let graphics = unsafe { CTFontCopyGraphicsFont(font, std::ptr::null_mut()) }?;
    // SAFETY: a Core Text `Copy` function returns its result retained once.
    let graphics = unsafe { CFRetained::from_raw(graphics) };
    let size = CGFloat::from(size);
    let attributes = attributes.map_or(std::ptr::null(), std::ptr::from_ref);
    // SAFETY: the font and the attributes are valid for the call; null pointers ask for the defaults.
    let font =
        unsafe { CTFontCreateWithGraphicsFont(&graphics, size, std::ptr::null(), attributes) }?;
    // SAFETY: a Core Text `Create` function returns its result retained once.
    Some(unsafe { CFRetained::from_raw(font) })
}

fn map_to_glyphs(font: &CFType, units: &[u16], out: &mut [u16]) {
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

fn font_source(font: &CFType) -> Option<FontSource> {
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
        face: FaceId::Name(name.and_then(take_string)?),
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
    fn bold_text_makes_thin_letters_less_heavier_than_others() {
        let weights = [100, 200, 300, 400, 500, 600, 700, 800, 900];
        assert_eq!(weights.map(|weight| heavier(weight, 0)), weights);
        let bold = weights.map(|weight| heavier(weight, 200));
        assert_eq!(bold, [200, 300, 400, 600, 700, 800, 900, 900, 900]);
    }

    #[test]
    fn latin_needs_no_other_font() {
        assert!(find_fallback("Hello, world", 400, false, None).is_empty());
        assert!(find_fallback("Hello, world", 700, true, Some(34.0)).is_empty());
    }

    #[test]
    fn an_emoji_brings_the_emoji_font_alone() {
        let found = find_fallback("Party 🎉🎉 now", 400, false, None);
        assert_eq!(found.len(), 1, "{found:?}");
        assert!(name(&found[0].file).contains("Emoji"), "{found:?}");
    }

    #[test]
    fn a_color_glyph_is_drawn_premultiplied_where_it_sits() {
        let source = &find_fallback("🎉", 400, false, None)[0];
        let units: Vec<u16> = "🎉".encode_utf16().collect();
        let mut drawn = vec![0; units.len()];
        with_font(source, 32.0, |font| {
            map_to_glyphs(font, &units, &mut drawn);
            Some(())
        });

        let (image, [left, top]) =
            paint_glyph(source, drawn[0], 32.0).expect("the emoji's picture");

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
        let pixels = image.pixels();
        let texels = pixels.chunks_exact(4);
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
        let found = find_fallback("日本 and مرحبا", 400, false, None);
        assert_eq!(found.len(), 2, "{found:?}");
    }

    #[test]
    fn a_heavier_text_brings_a_heavier_font() {
        let [regular, bold] = [400, 700].map(|weight| find_fallback("שלום", weight, false, None));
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
            let of =
                |weight, italic| find_design(design, weight, italic, Some(17.0)).expect("a font");
            let [regular, bold, slanted] = [of(400, false), of(700, false), of(700, true)];
            assert_eq!(regular.file, bold.file);
            assert_ne!(regular.axes, bold.axes, "{design:?}");
            assert_eq!(slanted.file != bold.file, slants, "{design:?}");
        }
    }

    #[test]
    fn an_outline_is_told_in_ems_whatever_its_font_keeps_it_as() {
        let source = &find_fallback("漢", 400, false, Some(34.0))[0];
        let mut drawn = [0];
        with_font(source, 32.0, |font| {
            map_to_glyphs(font, &['漢' as u16], &mut drawn);
            Some(())
        });
        let (mut starts, mut ends) = (0, 0);
        let mut within = true;
        let found = glyph_outline(source, drawn[0], &mut |step| {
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
        assert!(found && within);
        assert!(starts > 1 && starts == ends, "{starts} and {ends}");
    }

    #[test]
    fn an_emoji_has_as_many_pixels_as_its_size() {
        for size in [24.0, 28.0, 34.0] {
            let source = &find_fallback("🦀", 400, false, Some(size))[0];
            let mut glyphs = [0; 2];
            with_font(source, size, |font| {
                map_to_glyphs(font, &[0xd83e, 0xdd80], &mut glyphs);
                Some(())
            });
            let (image, _) = paint_glyph(source, glyphs[0], size * 3.0).expect("a crab");
            let side = size as u32 * 3;
            assert_eq!([image.width(), image.height()], [side; 2]);
        }
    }
}
