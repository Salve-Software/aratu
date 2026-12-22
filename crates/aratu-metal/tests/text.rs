//! Compares text with Core Text's: the same string has to be as wide in Aratu as in UIKit.
#![cfg(target_vendor = "apple")]

use std::ptr::NonNull;

use aratu_metal::fonts::PLATFORM;
use aratu_scene::{Rgba, Scene};
use aratu_text::{Ink, TextStyle, TextSystem, Weight};
use objc2_core_foundation::{
    CFAttributedString, CFDictionary, CFRetained, CFString, CFType, CGFloat,
};

/// `kCTFontUIFontSystem` and `kCTFontUIFontEmphasizedSystem`.
const FONTS: [(u32, Weight); 2] = [(2, Weight::REGULAR), (3, Weight::BOLD)];
/// `kCTFontTraitItalic`.
const ITALIC: u32 = 1;

/// How far off a line may be, in parts of its width, whose font kerns letters with the space.
const SPACED: f32 = 0.005;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontCreateUIFontForLanguage(
        kind: u32,
        size: CGFloat,
        language: *const CFString,
    ) -> Option<NonNull<CFType>>;
    fn CTFontCreateCopyWithSymbolicTraits(
        font: &CFType,
        size: CGFloat,
        matrix: *const std::ffi::c_void,
        traits: u32,
        mask: u32,
    ) -> Option<NonNull<CFType>>;
    fn CTLineCreateWithAttributedString(string: &CFAttributedString) -> NonNull<CFType>;
    fn CTLineGetTypographicBounds(
        line: &CFType,
        ascent: *mut CGFloat,
        descent: *mut CGFloat,
        leading: *mut CGFloat,
    ) -> CGFloat;
    static kCTFontAttributeName: &'static CFString;
}

/// How wide Core Text sets a line in a font of the interface.
fn width_in_core_text(text: &str, kind: u32, italic: bool, size: f32) -> f32 {
    let null = std::ptr::null_mut();
    let size = CGFloat::from(size);
    // SAFETY: a null language is the user's, the dictionary holds a font for the attribute that
    // takes one, and null bounds are not written. What `Create` returns is owned once.
    unsafe {
        let font = CTFontCreateUIFontForLanguage(kind, size, std::ptr::null());
        let font = CFRetained::from_raw(font.expect("the interface font"));
        let traits = if italic { ITALIC } else { 0 };
        let font =
            CTFontCreateCopyWithSymbolicTraits(&font, size, std::ptr::null(), traits, ITALIC);
        let font = CFRetained::from_raw(font.expect("the interface font"));
        let attributes = CFDictionary::from_slices(&[kCTFontAttributeName], &[&*font]);
        let string = CFString::from_str(text);
        let string = CFAttributedString::new(None, Some(&string), Some(attributes.as_opaque()));
        let line = CTLineCreateWithAttributedString(&string.expect("a string"));
        CTLineGetTypographicBounds(CFRetained::from_raw(line).as_ref(), null, null, null) as f32
    }
}

#[test]
fn a_line_is_as_wide_as_the_system_sets_it() {
    let texts = [
        ("Low tide is at 6:12 on Saturday", 0.001),
        ("The parts are ordered this week", 0.001),
        ("sideways", 0.001),
        ("WAVES AVENUE, Tokyo 2047", SPACED),
    ];
    let mut system = TextSystem::new();
    for (kind, weight) in FONTS {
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
                    let there = width_in_core_text(text, kind, italic, size);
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
    for (kind, weight) in FONTS {
        for size in [9.0, 13.0, 16.0, 17.0, 19.0, 20.0, 23.0, 32.0, 48.0] {
            for text in texts {
                let style = TextStyle {
                    weight,
                    ..TextStyle::new(size, Rgba::BLACK)
                };
                let (here, _) = system.measure(text, style, None);
                let there = width_in_core_text(text, kind, false, size);
                assert!(
                    (here - there).abs() <= there * 0.002,
                    "{text} at {size} in {weight:?}: {here} and {there} in Core Text"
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
        let mut paragraph = system.paragraph("🎉", TextStyle::new(size, Rgba::BLACK));
        let mut out = Vec::new();
        system.emit(&paragraph, 0..1, 3.0, &mut scene, &mut out);
        let [emoji] = out[..] else {
            panic!("one emoji, not {}", out.len());
        };
        assert!(matches!(emoji.ink, Ink::Color(_)));
        let baseline = system.baseline_in(&mut paragraph, None);
        let bottom = emoji.rect.y + emoji.rect.h - baseline;
        for (here, there) in [(emoji.rect.w, side), (emoji.rect.x, left), (bottom, under)] {
            assert!(
                (here - there).abs() <= 0.7,
                "at {size}: {:?} over a baseline at {baseline}, {here} for {there}",
                emoji.rect
            );
        }
    }
}
