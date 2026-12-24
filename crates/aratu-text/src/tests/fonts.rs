use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

use aratu_fonts::{FaceId, FontSource, PathCommand, Platform};
use aratu_scene::{Image, Rgba, Scene};

use super::{STYLE, glyphs, inks, sized, with_every_font, with_pictures};
use crate::{Ink, TextStyle, TextSystem, Weight};

#[test]
#[cfg(target_os = "macos")]
fn text_the_interface_font_does_not_cover_brings_in_the_fonts_that_do() {
    let mut system = with_every_font();
    let mut scene = Scene::new();

    let latin = glyphs(&mut system, &mut scene, "Aratu");
    assert_eq!(latin.len(), 5);
    assert_eq!(
        system.typesetter.get_mut().styles[0].fonts.len(),
        1,
        "the interface font alone"
    );

    let kanji = glyphs(&mut system, &mut scene, "日本");
    assert_eq!(kanji.len(), 2, "drawn with a font that has them");
    assert_eq!(
        system.typesetter.get_mut().styles[0].fonts.len(),
        2,
        "and only that one"
    );
}

fn locating(locate: aratu_fonts::FindFallback) -> TextSystem {
    TextSystem::new().with_platform(Platform {
        find_fallback: Some(locate),
        ..Platform::default()
    })
}

#[cfg(target_os = "macos")]
fn in_file(file: &str, name: &str) -> Vec<FontSource> {
    vec![FontSource {
        face: FaceId::Name(name.into()),
        ..FontSource::from(PathBuf::from(file))
    }]
}

#[cfg(target_os = "macos")]
#[test]
fn the_font_a_platform_names_is_the_instance_of_that_name() {
    fn hebrew(_: &str, weight: u16, _: bool, _: Option<f32>) -> Vec<FontSource> {
        let name = if weight > 400 {
            ".SFHebrew-Bold"
        } else {
            ".SFHebrew-Regular"
        };
        in_file("/System/Library/Fonts/SFHebrew.ttf", name)
    }
    let mut system = locating(hebrew);
    let mut width = |weight| {
        let paragraph = system.paragraph("שלום", sized(16.0, weight));
        let cut = system
            .typesetter
            .get_mut()
            .styles
            .last()
            .expect("a style")
            .fonts[1];
        let coords = system
            .typesetter
            .get_mut()
            .fonts
            .instance(cut)
            .font
            .normalized_coords()
            .to_vec();
        (paragraph.extent().0, coords)
    };
    let (regular, plain) = width(Weight::REGULAR);
    let (bold, heavy) = width(Weight::BOLD);
    assert!(bold > regular, "{bold} and {regular}");
    assert_ne!(plain, heavy);
}

#[cfg(target_os = "macos")]
#[test]
fn a_font_found_for_a_style_serves_the_ones_that_ask_the_same() {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    fn hebrew(_: &str, _: u16, _: bool, _: Option<f32>) -> Vec<FontSource> {
        ASKED.fetch_add(1, Ordering::SeqCst);
        in_file("/System/Library/Fonts/SFHebrew.ttf", ".SFHebrew-Regular")
    }
    let mut system = locating(hebrew);
    for letter_spacing in [0.0, 1.0, 2.0] {
        for size in [9.0, 12.0, 17.0] {
            let style = TextStyle::new(size, Rgba::BLACK);
            let style = TextStyle {
                letter_spacing,
                ..style
            };
            system.paragraph("שלום", style);
        }
    }
    assert_eq!(ASKED.load(Ordering::SeqCst), 1);
}

#[test]
fn a_letter_no_font_has_is_looked_for_once() {
    static ASKED: AtomicUsize = AtomicUsize::new(0);
    fn nothing(_: &str, _: u16, _: bool, _: Option<f32>) -> Vec<FontSource> {
        ASKED.fetch_add(1, Ordering::SeqCst);
        Vec::new()
    }
    let mut system = locating(nothing);
    for text in ["\u{10ffff}", "a \u{10ffff}", "\u{10ffff}\u{10ffff}"] {
        let paragraph = system.paragraph(text, STYLE);
        assert!(paragraph.extent().0 > 0.0, "a box stands for it");
    }
    assert_eq!(ASKED.load(Ordering::SeqCst), 1);
}

#[cfg(target_os = "macos")]
#[test]
fn a_letter_that_asks_for_color_has_it() {
    let mut system = with_pictures();
    let mut scene = Scene::new();
    let mut is_in_color = |text: &str| {
        let paragraph = system.paragraph(text, STYLE);
        let inks = inks(&mut system, &paragraph, &mut scene);
        assert_eq!(inks.len(), 1, "{text}");
        matches!(inks[0].1, Ink::Color(_))
    };
    for text in ["❤\u{fe0f}", "1\u{fe0f}\u{20e3}", "🎉"] {
        assert!(is_in_color(text), "{text}");
    }
    assert!(!is_in_color("1"));
}

#[cfg(target_os = "macos")]
#[test]
fn the_platform_tells_an_outline_its_font_does_not() {
    const CHINESE: &str = "/System/Library/PrivateFrameworks/FontServices.framework/Resources\
        /Reserved/PingFangUI.ttc";
    if !PathBuf::from(CHINESE).exists() {
        return;
    }
    fn chinese(_: &str, _: u16, _: bool, _: Option<f32>) -> Vec<FontSource> {
        in_file(CHINESE, ".PingFangUITextTC-Semibold")
    }
    fn square(source: &FontSource, glyph: u16, each: &mut dyn FnMut(PathCommand)) -> bool {
        assert_eq!(
            source.face,
            FaceId::Name(".PingFangUITextTC-Semibold".into())
        );
        assert_ne!(glyph, 0);
        each(PathCommand::Move([0.0, 0.0]));
        for corner in [[1.0, 0.0], [1.0, 0.5], [0.0, 0.5]] {
            each(PathCommand::Line(corner));
        }
        each(PathCommand::Close);
        true
    }
    let mut system = TextSystem::new().with_platform(Platform {
        find_fallback: Some(chinese),
        outline: Some(square),
        ..Platform::default()
    });
    let mut scene = Scene::new();
    let drawn = glyphs(&mut system, &mut scene, "漢字");
    assert_eq!(drawn.len(), 2);
    let [_, _, width, height] = drawn[0].1.atlas;
    assert_eq!((width, height), (32, 16), "16 points at 2x");
}

#[cfg(target_os = "macos")]
#[test]
fn the_platform_draws_a_color_glyph_whose_picture_is_not_read() {
    fn draw(source: &FontSource, glyph: u16, size: f32) -> Option<(Image, [i32; 2])> {
        assert!(source.file.ends_with("Apple Color Emoji.ttc"), "{source:?}");
        assert_eq!(size, 32.0);
        assert_ne!(glyph, 0);
        Some((Image::new(4, 2, vec![255; 32])?, [-1, 3]))
    }
    let mut system = TextSystem::new().with_platform(Platform {
        installed_fonts: Some(aratu_fonts::installed),
        paint: Some(draw),
        ..Platform::default()
    });
    let mut scene = Scene::new();
    let paragraph = system.paragraph("a🎉", STYLE);
    let inks = inks(&mut system, &paragraph, &mut scene);
    assert!(matches!(inks[0].1, Ink::Mask(_)));
    assert!(matches!(inks[1].1, Ink::Color(_)));
    assert_eq!([inks[1].0.w, inks[1].0.h], [2.0, 1.0]);
    assert_eq!(scene.images.len(), 1);
}
