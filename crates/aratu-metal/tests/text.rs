//! Compares the widths and the heights of texts with Core Text's.
#![cfg(target_vendor = "apple")]
#![expect(unsafe_code, reason = "asks Objective-C what is on the screen")]

use std::ptr::NonNull;

use aratu_metal::fonts::PLATFORM;
use aratu_scene::{Rgba, Scene};
use aratu_text::{FontFamily, Ink, TextStyle, TextSystem, Weight};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::{AnyClass, AnyObject};
use objc2_core_foundation::{
    CFAttributedString, CFDictionary, CFNumber, CFRetained, CFString, CFType, CGFloat,
};

const SYSTEM: u32 = 2;
const ITALIC: i32 = 1;
const WEIGHTS: [f64; 9] = [-0.8, -0.6, -0.4, 0.0, 0.23, 0.3, 0.4, 0.56, 0.62];

// Fonts that kern letters with the space, which Aratu does not.
const SPACED: f32 = 0.01;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontCreateUIFontForLanguage(
        kind: u32,
        size: CGFloat,
        language: *const CFString,
    ) -> Option<NonNull<CFType>>;
    #[cfg(target_os = "macos")]
    fn CTFontCreateWithName(
        name: &CFString,
        size: CGFloat,
        matrix: *const std::ffi::c_void,
    ) -> Option<NonNull<CFType>>;
    fn CTFontCopyFontDescriptor(font: &CFType) -> NonNull<CFType>;
    fn CTFontDescriptorCreateCopyWithAttributes(
        descriptor: &CFType,
        attributes: &CFDictionary,
    ) -> Option<NonNull<CFType>>;
    fn CTFontCreateWithFontDescriptor(
        descriptor: &CFType,
        size: CGFloat,
        matrix: *const std::ffi::c_void,
    ) -> Option<NonNull<CFType>>;
    fn CTLineCreateWithAttributedString(string: &CFAttributedString) -> NonNull<CFType>;
    fn CTLineGetTypographicBounds(
        line: &CFType,
        ascent: *mut CGFloat,
        descent: *mut CGFloat,
        leading: *mut CGFloat,
    ) -> CGFloat;
    static kCTFontAttributeName: &'static CFString;
    static kCTFontTraitsAttribute: &'static CFString;
    static kCTFontWeightTrait: &'static CFString;
    static kCTFontSymbolicTrait: &'static CFString;
}

fn interface_font(weight: Weight, italic: bool, size: f32) -> CFRetained<CFType> {
    let size = CGFloat::from(size);
    let heaviness = CFNumber::new_f64(WEIGHTS[usize::from(weight.0) / 100 - 1]);
    let slant = CFNumber::new_i32(if italic { ITALIC } else { 0 });
    // SAFETY: each dictionary holds what its keys take, and each result is owned once.
    unsafe {
        let font = CTFontCreateUIFontForLanguage(SYSTEM, size, std::ptr::null());
        let font = CFRetained::from_raw(font.expect("the interface font"));
        let traits = [kCTFontWeightTrait, kCTFontSymbolicTrait];
        let traits = CFDictionary::from_slices(&traits, &[&*heaviness, &*slant]);
        let asked = CFDictionary::from_slices(&[kCTFontTraitsAttribute], &[traits.as_opaque()]);
        let descriptor = CFRetained::from_raw(CTFontCopyFontDescriptor(&font));
        let descriptor = CTFontDescriptorCreateCopyWithAttributes(&descriptor, asked.as_opaque());
        let descriptor = CFRetained::from_raw(descriptor.expect("a descriptor"));
        let font = CTFontCreateWithFontDescriptor(&descriptor, size, std::ptr::null());
        CFRetained::from_raw(font.expect("the interface font"))
    }
}

fn width_in_core_text(text: &str, weight: Weight, italic: bool, size: f32) -> f32 {
    width_in(&interface_font(weight, italic, size), text)
}

fn width_in(font: &CFType, text: &str) -> f32 {
    let [width, ..] = bounds_in(font, text);
    width
}

// The width, and what is above and below the baseline.
fn bounds_in(font: &CFType, text: &str) -> [f32; 3] {
    let [mut ascent, mut descent] = [0.0; 2];
    // SAFETY: the dictionary holds a font for the attribute that takes one; the result is owned
    // once, and the numbers are written while they are borrowed.
    unsafe {
        let attributes = CFDictionary::from_slices(&[kCTFontAttributeName], &[font]);
        let string = CFString::from_str(text);
        let string = CFAttributedString::new(None, Some(&string), Some(attributes.as_opaque()));
        let line = CTLineCreateWithAttributedString(&string.expect("a string"));
        let line = CFRetained::from_raw(line);
        let leading = std::ptr::null_mut();
        let width = CTLineGetTypographicBounds(&line, &raw mut ascent, &raw mut descent, leading);
        [width, ascent, descent].map(|side| side as f32)
    }
}

#[test]
fn a_line_is_as_wide_as_the_system_sets_it() {
    let texts = [
        ("Low tide is at 6:12 on Saturday", 0.002),
        ("The parts are ordered this week", 0.002),
        ("sideways", 0.002),
        ("WAVES AVENUE, Tokyo 2047", SPACED),
    ];
    let mut system = TextSystem::new().with_platform(PLATFORM);
    for weight in (1..=9).map(|step| Weight(100 * step)) {
        for italic in [false, true] {
            for size in [
                9.0, 11.0, 13.0, 14.0, 16.0, 17.0, 20.0, 22.0, 28.0, 34.0, 60.0,
            ] {
                for (text, slack) in texts {
                    let style = TextStyle {
                        weight,
                        italic,
                        ..TextStyle::new(size, Rgba::BLACK)
                    };
                    let (here, _) = system.measure(text, style, None);
                    let there = width_in_core_text(text, weight, italic, size);
                    assert!(
                        (here - there).abs() <= there * slack,
                        "{text:?} at {size} in {weight:?}, italic {italic}: \
                         {here} and {there} in Core Text"
                    );
                }
            }
        }
    }
}

#[test]
fn a_row_is_as_tall_as_the_font_of_the_system() {
    let mut system = TextSystem::new().with_platform(PLATFORM);
    for weight in [Weight::REGULAR, Weight::SEMIBOLD, Weight::BLACK] {
        for italic in [false, true] {
            for size in [10.0, 12.0, 17.0, 34.0] {
                let style = TextStyle {
                    weight,
                    italic,
                    ..TextStyle::new(size, Rgba::BLACK)
                };
                let paragraph = system.paragraph("Low tide", style);
                let here = [paragraph.baseline(), paragraph.line_height()];
                let font = interface_font(weight, italic, size);
                let [_, ascent, descent] = bounds_in(&font, "Low tide");
                let there = [ascent, ascent + descent];
                for (here, there) in here.into_iter().zip(there) {
                    assert!((here - there).abs() < 0.001, "{here} and {there} at {size}");
                }
            }
        }
    }
}

#[test]
fn a_line_without_spaces_may_break_between_its_words() {
    let find_breaks = PLATFORM.line_breaks.expect("a dictionary");
    let words = |line: &str| {
        let mut ends = find_breaks(line);
        ends.push(line.len());
        let parts = ends
            .windows(2)
            .map(|ends| line[ends[0]..ends[1]].to_owned());
        parts.collect::<Vec<_>>()
    };
    assert_eq!(words("ภาษาไทย เป็น"), ["ภาษา", "ไทย ", "เป็น"]);
    assert_eq!(words("👍🏽 ພາສາລາວ"), ["👍🏽 ", "ພາສາ", "ລາວ"]);
    assert_eq!(words("ភាសាកំណើត"), ["ភាសា", "កំណើត"]);
    assert_eq!(words("မြန်မာဘာသာစကား"), ["မြန်မာဘာသာ", "စကား"]);
    assert!(words("").is_empty());
}

#[test]
fn text_of_any_script_is_as_wide_as_the_system_sets_it() {
    let texts = [
        "漢字",
        "你好世界",
        "かなカナ",
        "한국어 텍스트",
        "مرحبا بالعالم",
        "שלום עולם",
        "हिन्दी में",
        "ภาษาไทย",
        "ქართული",
        "Ωμέγα",
        "a🎉b",
        "❤\u{fe0f}",
        "👨‍👩‍👧",
    ];
    let mut system = TextSystem::new().with_platform(PLATFORM);
    for weight in [Weight::REGULAR, Weight::SEMIBOLD, Weight::BOLD] {
        for size in [9.0, 13.0, 16.0, 17.0, 19.0, 20.0, 23.0, 32.0, 48.0] {
            for text in texts {
                let style = TextStyle {
                    weight,
                    ..TextStyle::new(size, Rgba::BLACK)
                };
                let (here, _) = system.measure(text, style, None);
                let there = width_in_core_text(text, weight, false, size);
                assert!(
                    (here - there).abs() <= there * 0.002,
                    "{text} at {size} in {weight:?}: {here} and {there} in Core Text"
                );
            }
        }
    }
}

#[test]
#[cfg(target_os = "macos")]
fn a_text_in_a_font_of_the_app_is_as_wide_as_the_system_sets_it() {
    type Kinds = &'static [(u16, bool)];
    const FONTS: [(&str, &str, Kinds); 3] = [
        ("Supplemental/Georgia.ttf", "Georgia", &[(400, false)]),
        (
            "HelveticaNeue.ttc",
            "HelveticaNeue",
            &[(300, false), (400, false), (500, false), (700, true)],
        ),
        (
            "Avenir Next.ttc",
            "AvenirNext",
            &[(600, false), (400, true)],
        ),
    ];
    let mut system = TextSystem::new().with_platform(PLATFORM);
    for (file, name, kinds) in FONTS {
        let bytes = std::fs::read(format!("/System/Library/Fonts/{file}")).expect("a font");
        let files = Box::leak(Box::new([&*Box::leak(bytes.into_boxed_slice())]));
        let family: &FontFamily = Box::leak(Box::new(FontFamily::new(files)));
        for ((weight, italic), size) in kinds.iter().flat_map(|kind| [(*kind, 13.0), (*kind, 30.0)])
        {
            let style = TextStyle {
                family: Some(family),
                weight: Weight(weight),
                italic,
                ..TextStyle::new(size, Rgba::BLACK)
            };
            let kind = match (weight, italic) {
                (300, _) => "-Light",
                (500, _) => "-Medium",
                (600, _) => "-DemiBold",
                (700, true) => "-BoldItalic",
                (_, true) => "-Italic",
                _ if name == "AvenirNext" => "-Regular",
                _ => "",
            };
            let named = CFString::from_str(&format!("{name}{kind}"));
            // SAFETY: a null matrix is the identity, and what `Create` returns is owned once.
            let font = unsafe {
                let font = CTFontCreateWithName(&named, CGFloat::from(size), std::ptr::null());
                CFRetained::from_raw(font.expect("a font of macOS"))
            };
            let (here, _) = system.measure("Low tide is at 6:12", style, None);
            let there = width_in(&font, "Low tide is at 6:12");
            assert!(
                (here - there).abs() <= there * 0.002,
                "{named} at {size}: {here} and {there} in Core Text"
            );
        }
    }
}

fn designed(design: &str, weight: Weight, size: f32) -> CFRetained<CFType> {
    let name = if cfg!(target_os = "macos") {
        c"NSFont"
    } else {
        c"UIFont"
    };
    let class = AnyClass::get(name).expect("the class of fonts");
    let design = objc2_foundation::NSString::from_str(design);
    let (size, weight) = (f64::from(size), WEIGHTS[usize::from(weight.0) / 100 - 1]);
    // SAFETY: both classes have these methods, and their fonts are toll-free bridged to Core Text.
    unsafe {
        let font: Retained<AnyObject> = msg_send![class, systemFontOfSize: size, weight: weight];
        let descriptor: Retained<AnyObject> = msg_send![&*font, fontDescriptor];
        let descriptor: Option<Retained<AnyObject>> =
            msg_send![&*descriptor, fontDescriptorWithDesign: &*design];
        let descriptor = descriptor.expect("a font of the design");
        let font: Retained<AnyObject> =
            msg_send![class, fontWithDescriptor: &*descriptor, size: size];
        CFRetained::retain(NonNull::from(&*font).cast::<CFType>())
    }
}

#[test]
fn the_systems_other_fonts_are_as_wide_as_the_system_sets_them() {
    let mut system = TextSystem::new().with_platform(PLATFORM);
    for (family, design) in [
        (&FontFamily::MONOSPACED, "NSCTFontUIFontDesignMonospaced"),
        (&FontFamily::SERIF, "NSCTFontUIFontDesignSerif"),
        (&FontFamily::ROUNDED, "NSCTFontUIFontDesignRounded"),
    ] {
        for weight in [100, 300, 400, 500, 600, 700, 800, 900].map(Weight) {
            for size in [9.0, 11.0, 16.0, 17.0, 24.0, 48.0] {
                let style = TextStyle {
                    family: Some(family),
                    weight,
                    ..TextStyle::new(size, Rgba::BLACK)
                };
                let words = "let tide = 6.12; on Saturday";
                let (here, _) = system.measure(words, style, None);
                let there = width_in(&designed(design, weight, size), words);
                assert!(
                    (here - there).abs() <= there * 0.002,
                    "{design} at {size} in {weight:?}: {here} and {there} in the system's"
                );
            }
        }
    }
}

#[test]
fn letters_of_any_script_are_drawn() {
    let mut system = TextSystem::new().with_platform(PLATFORM);
    let mut scene = Scene::new();
    for (text, letters) in [
        ("漢字", 2),
        ("かな", 2),
        ("한국어", 3),
        ("שלום", 4),
        ("ไทย", 3),
        ("ქართული", 7),
    ] {
        for size in [17.0, 34.0] {
            let paragraph = system.paragraph(text, TextStyle::new(size, Rgba::BLACK));
            let mut out = Vec::new();
            system.emit(&paragraph, 0..1, 2.0, &mut scene, &mut out);
            let masks = out.iter().filter(|glyph| matches!(glyph.ink, Ink::Mask(_)));
            assert_eq!(masks.count(), letters, "{text} at {size}");
        }
    }
}

#[test]
fn an_emoji_is_as_large_and_as_low_as_the_system_draws_it() {
    let mut system = TextSystem::new().with_platform(PLATFORM);
    let mut scene = Scene::new();
    for (size, side, left, under) in [
        (13.0, 16.25, 0.943, 3.25),
        (17.0, 20.5, 1.148, 3.875),
        (20.0, 22.0, 1.21, 3.5),
        (32.0, 32.0, 1.696, 4.0),
    ] {
        let paragraph = system.paragraph("🎉", TextStyle::new(size, Rgba::BLACK));
        let mut out = Vec::new();
        system.emit(&paragraph, 0..1, 3.0, &mut scene, &mut out);
        let [emoji] = out[..] else {
            panic!("one emoji, not {}", out.len());
        };
        assert!(matches!(emoji.ink, Ink::Color(_)));
        let baseline = paragraph.baseline();
        let bottom = emoji.rect.y + emoji.rect.h - baseline;
        let under = if cfg!(target_os = "ios") {
            under + size / 40.0
        } else {
            under
        };
        for (here, there) in [(emoji.rect.w, side), (emoji.rect.x, left), (bottom, under)] {
            assert!(
                (here - there).abs() <= 0.7,
                "at {size}: {:?} over a baseline at {baseline}, {here} for {there}",
                emoji.rect
            );
        }
    }
}

#[test]
fn an_icon_of_the_system_fills_its_square_and_is_heavier_in_bold() {
    let draw = PLATFORM.draw_symbol.expect("SF Symbols");
    let whole = |icon: [f32; 2]| {
        let past = icon.map(|side| 30.0 * (1.0 - side / icon[0].max(icon[1])));
        ([60, 60], [past, past.map(|past| 60.0 - past)])
    };
    let ink = |name, weight| {
        let coverage = draw(name, weight, 60.0, &mut { whole }).expect("an icon");
        assert_eq!(coverage.len(), 60 * 60);
        let rows = coverage.chunks_exact(60);
        let has_ink = |row: &&[u8]| row.iter().any(|covered| *covered > 100);
        let (all, inked) = (coverage.iter(), rows.clone().filter(has_ink).count());
        let top = rows.take(30).flatten().map(|covered| u64::from(*covered));
        let top: u64 = top.sum();
        let all: u64 = all.map(|covered| u64::from(*covered)).sum();
        (all, inked, top)
    };
    for name in ["house", "safari", "star.fill", "gearshape"] {
        let (regular, rows, _) = ink(name, 400);
        assert!(
            regular > 0 && (40..=60).contains(&rows),
            "{name}: {rows} rows"
        );
        let (black, ..) = ink(name, 900);
        assert!(black >= regular, "{name}: {black} and {regular}");
    }
    let (all, _, top) = ink("arrowtriangle.up.fill", 400);
    assert!(top * 2 < all, "it stands on its base: {top} of {all}");
    assert_eq!(draw("no.such.icon", 400, 60.0, &mut { whole }), None);
}

#[test]
fn icons_of_the_system_have_a_size_of_their_own_beside_a_text() {
    let measure = PLATFORM.measure_symbol.expect("SF Symbols");
    let size = |name, weight, font_size| measure(name, weight, font_size).expect("an icon");
    let [wide, tall] = size("magnifyingglass", 400, 18.0);
    let [wider, taller] = size("person.2.fill", 400, 18.0);
    assert!(wider > 1.3 * wide, "{wider} and {wide}");
    assert!((14.0..24.0).contains(&tall) && (14.0..24.0).contains(&taller));
    let [twice, _] = size("magnifyingglass", 400, 36.0);
    assert!((twice / wide - 2.0).abs() < 0.1, "{twice} and {wide}");
    let [light, heavy] = [300, 900].map(|weight| size("person.2.fill", weight, 100.0));
    assert!(heavy[0] > light[0], "{heavy:?} and {light:?}");
    let draw = PLATFORM.draw_symbol.expect("SF Symbols");
    let mut drawn = [0.0; 2];
    draw("person.2.fill", 900, 18.0, &mut |icon| {
        drawn = icon;
        ([1, 1], [[0.0; 2], [1.0; 2]])
    });
    assert_eq!(drawn, size("person.2.fill", 900, 18.0));
    assert_eq!(measure("no.such.icon", 400, 18.0), None);
}

#[test]
fn an_icon_of_the_system_is_stretched_and_cut_where_it_is_put() {
    let draw = PLATFORM.draw_symbol.expect("SF Symbols");
    let mut below = |_: [f32; 2]| ([80, 40], [[-40.0, 20.0], [40.0, 60.0]]);
    let square = draw("square.fill", 400, 40.0, &mut below).expect("an icon");
    assert_eq!(square.len(), 80 * 40);
    let at = |x: usize, y: usize| square[y * 80 + x];
    assert_eq!([at(0, 39), at(20, 34)], [255; 2]);
    assert_eq!([at(0, 15), at(50, 39), at(79, 0)], [0; 3]);
}
