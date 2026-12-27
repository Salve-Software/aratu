use std::path::PathBuf;
use std::sync::LazyLock;

use aratu_fonts::{Design, FaceId, FontSource, Platform};
use aratu_scene::Scene;

use super::{STYLE, emitted, inks, with_every_font};
use crate::tests::sized;
use crate::{FontFamily, TextStyle, TextSystem, Weight};

#[cfg(target_os = "macos")]
fn georgia_in<const FILES: usize>(kinds: [&str; FILES]) -> &'static FontFamily {
    let files = kinds.map(|kind| {
        let file = format!("/System/Library/Fonts/Supplemental/Georgia{kind}.ttf");
        let bytes = std::fs::read(file).expect("a font of macOS");
        &*Box::leak(bytes.into_boxed_slice())
    });
    Box::leak(Box::new(FontFamily::new(Box::leak(Box::new(files)))))
}

#[cfg(target_os = "macos")]
pub(super) fn georgia() -> &'static FontFamily {
    georgia_in(["", " Bold", " Italic", " Bold Italic"])
}

#[test]
#[cfg(target_os = "macos")]
fn a_text_is_set_in_the_family_it_asks_for() {
    let mut system = with_every_font();
    let family = georgia();
    let mut width = |family, weight, italic| {
        let style = TextStyle {
            family,
            weight,
            italic,
            ..STYLE
        };
        system.measure("Low tide", style, None).0
    };
    let interface = width(None, Weight::REGULAR, false);
    let kinds = [
        (Weight::REGULAR, false),
        (Weight::BOLD, false),
        (Weight::REGULAR, true),
        (Weight::BOLD, true),
    ];
    let widths = kinds.map(|(weight, italic)| width(Some(family), weight, italic));
    for (at, one) in widths.iter().enumerate() {
        let others = widths[at + 1..].iter().chain([&interface]);
        assert!(others.into_iter().all(|other| other != one), "{widths:?}");
    }
    let nearest = width(Some(family), Weight::SEMIBOLD, false);
    assert_eq!(nearest, widths[1], "the nearest weight there is");
    assert_eq!(width(None, Weight::REGULAR, false), interface);
}

#[test]
#[cfg(target_os = "macos")]
fn a_font_with_no_bold_has_its_lines_thickened_for_one() {
    let mut system = with_every_font();
    let mut scene = Scene::new();
    let mut drawn = |family, weight| {
        let style = TextStyle {
            family: Some(family),
            ..sized(100.0, weight)
        };
        let paragraph = system.paragraph("l", style);
        let glyphs = emitted(&mut system, &paragraph, &mut scene);
        (paragraph.extent().0, glyphs[0].0, glyphs[0].1.atlas)
    };
    let alone = georgia_in([""]);
    let regular = drawn(alone, Weight::REGULAR);
    let (advance, thin, _) = regular;
    let (bold_advance, thick, _) = drawn(alone, Weight::BOLD);
    assert_eq!(bold_advance, advance, "it takes as much room");
    let [wider, taller] = [thick.w - thin.w, thick.h - thin.h];
    let more = 100.0 / 34.0;
    assert!((wider - more).abs() <= 0.5 && (taller - more).abs() <= 0.5);
    assert_eq!(thick.x, thin.x);
    assert!((thick.y + thick.h - thin.y - thin.h).abs() <= 0.5);

    assert_eq!(drawn(alone, Weight::MEDIUM), regular);
    let whole = georgia();
    let its_own = drawn(whole, Weight::BOLD);
    assert_eq!(drawn(whole, Weight::BLACK), its_own);
}

#[test]
#[cfg(target_os = "macos")]
fn what_a_family_lacks_is_set_in_the_fonts_of_the_system() {
    let mut system = with_every_font();
    let style = TextStyle {
        family: Some(georgia()),
        ..STYLE
    };
    let alone = system.measure("潮", STYLE, None).0;
    let words = system.measure("Tide ", style, None).0;
    let both = system.measure("Tide 潮", style, None).0;
    assert!(alone > 10.0 && (both - words - alone).abs() < 0.01);

    let mut scene = Scene::new();
    let paragraph = system.paragraph("Tide 潮", style);
    assert_eq!(inks(&mut system, &paragraph, &mut scene).len(), 5);
}

#[test]
#[cfg(target_os = "macos")]
fn a_system_with_a_family_sets_every_text_in_it() {
    let family = Some(georgia());
    let style = TextStyle { family, ..STYLE };
    let asked = with_every_font().measure("Low tide", style, None);
    let mut system = with_every_font();
    system.set_family(family);
    assert_eq!(system.measure("Low tide", STYLE, None), asked);
}

#[cfg(target_os = "macos")]
fn menlo(design: Design, weight: u16, _: bool, size: Option<f32>) -> Option<FontSource> {
    let name = if weight > 400 {
        "Menlo-Bold"
    } else {
        "Menlo-Regular"
    };
    assert!(matches!(size, Some(12.0 | 16.0)), "{size:?}");
    (design == Design::Monospaced).then(|| FontSource {
        face: FaceId::Name(name.into()),
        ..FontSource::from(PathBuf::from("/System/Library/Fonts/Menlo.ttc"))
    })
}

#[test]
#[cfg(target_os = "macos")]
fn a_file_is_read_once_for_all_sizes_of_a_font_in_it() {
    static COPY: LazyLock<PathBuf> = LazyLock::new(|| {
        std::env::temp_dir().join(format!("aratu-menlo-{}.ttc", std::process::id()))
    });
    fn copied(design: Design, _: u16, _: bool, _: Option<f32>) -> Option<FontSource> {
        (design == Design::Monospaced).then(|| FontSource {
            face: FaceId::Name("Menlo-Regular".into()),
            ..FontSource::from(COPY.clone())
        })
    }
    std::fs::copy("/System/Library/Fonts/Menlo.ttc", &*COPY).expect("a copy");
    let mut system = TextSystem::new().with_platform(Platform {
        find_design: Some(copied),
        ..Platform::default()
    });
    let mut widths = |size| {
        let style = TextStyle {
            family: Some(&FontFamily::MONOSPACED),
            ..sized(size, Weight::REGULAR)
        };
        ["iiii", "WWWW"].map(|text| system.measure(text, style, None).0)
    };
    let [narrow, wide] = widths(12.0);
    std::fs::remove_file(&*COPY).expect("no copy left");
    assert_eq!(narrow, wide);
    let [narrow, wide] = widths(16.0);
    assert_eq!(narrow, wide, "another font, as the file is gone");
}

#[test]
#[cfg(target_os = "macos")]
fn a_font_of_the_system_is_asked_for_by_its_design() {
    let mut system = TextSystem::new().with_platform(Platform {
        find_design: Some(menlo),
        ..Platform::default()
    });
    let mut width = |family, text: &str, size, weight| {
        let style = TextStyle {
            family,
            ..sized(size, weight)
        };
        system.measure(text, style, None).0
    };
    let code = Some(&FontFamily::MONOSPACED);
    for size in [12.0, 16.0] {
        for weight in [Weight::REGULAR, Weight::BOLD] {
            let [narrow, wide] = ["iiii", "WWWW"].map(|text| width(code, text, size, weight));
            assert_eq!(narrow, wide, "every letter of Menlo is as wide as others");
        }
    }
    let serif = Some(&FontFamily::SERIF);
    let [asked, interface] = [serif, None].map(|family| width(family, "Tide", 16.0, Weight::BOLD));
    assert_eq!(asked, interface, "where there is none");
}
