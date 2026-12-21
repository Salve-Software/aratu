//! Compares text with Core Text's: the same string has to be as wide in Aratu as in UIKit.
#![cfg(target_vendor = "apple")]

use std::ptr::NonNull;

use aratu_scene::Rgba;
use aratu_text::{TextStyle, TextSystem, Weight};
use objc2_core_foundation::{
    CFAttributedString, CFDictionary, CFRetained, CFString, CFType, CGFloat,
};

/// `kCTFontUIFontSystem` and `kCTFontUIFontEmphasizedSystem`.
const FONTS: [(u32, Weight); 2] = [(2, Weight::REGULAR), (3, Weight::BOLD)];

/// How far off a line may be, in parts of its width, whose font kerns letters with the space.
const SPACED: f32 = 0.005;

#[link(name = "CoreText", kind = "framework")]
unsafe extern "C" {
    fn CTFontCreateUIFontForLanguage(
        kind: u32,
        size: CGFloat,
        language: *const CFString,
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
fn width_in_core_text(text: &str, kind: u32, size: f32) -> f64 {
    let null = std::ptr::null_mut();
    // SAFETY: a null language is the user's, the dictionary holds a font for the attribute that
    // takes one, and null bounds are not written. What `Create` returns is owned once.
    unsafe {
        let font = CTFontCreateUIFontForLanguage(kind, CGFloat::from(size), std::ptr::null());
        let font = CFRetained::from_raw(font.expect("the interface font"));
        let attributes = CFDictionary::from_slices(&[kCTFontAttributeName], &[&*font]);
        let string = CFString::from_str(text);
        let string = CFAttributedString::new(None, Some(&string), Some(attributes.as_opaque()));
        let line = CTLineCreateWithAttributedString(&string.expect("a string"));
        CTLineGetTypographicBounds(CFRetained::from_raw(line).as_ref(), null, null, null)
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
        for size in [
            9.0, 11.0, 13.0, 14.0, 16.0, 17.0, 20.0, 22.0, 28.0, 34.0, 60.0,
        ] {
            for (text, slack) in texts {
                let style = TextStyle {
                    weight,
                    ..TextStyle::new(size, Rgba::BLACK)
                };
                let (here, _) = system.measure(text, style, None);
                let there = width_in_core_text(text, kind, size) as f32;
                assert!(
                    (here - there).abs() <= there * slack,
                    "{text:?} at {size} in {weight:?}: {here} and {there} in Core Text"
                );
            }
        }
    }
}
