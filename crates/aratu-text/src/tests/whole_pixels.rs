//! Letters at whole pixels, as in a `TextView`.

use aratu_scene::Scene;

use super::{AS_TEXT_VIEW, SNAPPED, STYLE, emitted, inks_at, mask, with_every_font};
use crate::{Align, TextStyle, TextSystem};

const PHONE_SCALE: f32 = 2.625;

fn on_a_phone() -> TextSystem {
    let mut system = with_every_font();
    system.set_scale(PHONE_SCALE);
    system
}

fn is_whole(pixels: f32) -> bool {
    (pixels - pixels.round()).abs() < 0.001
}

#[test]
fn a_letter_has_one_raster_wherever_it_is() {
    let mut system = on_a_phone();
    let mut rasters = |style: TextStyle| {
        system.leave_scene();
        let paragraph = system.paragraph("crab ".repeat(20), style);
        let inks = inks_at(PHONE_SCALE, &mut system, &paragraph, &mut Scene::new());
        assert_eq!(inks.len(), 80);
        let mut regions: Vec<_> = inks.iter().map(|(_, ink)| mask(*ink).atlas).collect();
        regions.sort_unstable();
        regions.dedup();
        regions.len()
    };
    assert_eq!(rasters(SNAPPED), 4, "one for each letter");
    assert!(rasters(STYLE) > 4, "others between pixels");
}

#[test]
fn letters_are_whole_pixels_apart_but_for_their_kerning() {
    let mut system = on_a_phone();
    for text in ["nnnnnnnn", "o", "      ", "漢字漢字", "👍👍"] {
        for size in [11.0, 14.0, 17.0, 23.3] {
            let style = TextStyle { size, ..SNAPPED };
            let paragraph = system.paragraph(text, style);
            let letters = text.char_indices().map(|(at, _)| at);
            for at in letters.chain([text.len()]) {
                let x = system.caret(&paragraph, at.into())[0] * PHONE_SCALE;
                assert!(is_whole(x), "{x} at {at} of {text} of {size}");
            }
        }
    }
}

#[test]
#[cfg(target_os = "macos")]
fn letters_take_the_size_below_and_are_drawn_at_the_nearest() {
    let mut system = on_a_phone();
    let mut seen = |pixels: f32| {
        system.leave_scene();
        let style = TextStyle {
            family: Some(super::families::georgia()),
            size: pixels / PHONE_SCALE,
            ..SNAPPED
        };
        let paragraph = system.paragraph("mangrove", style);
        let mut scene = Scene::new();
        let inks = inks_at(PHONE_SCALE, &mut system, &paragraph, &mut scene);
        let sides = inks
            .iter()
            .map(|(rect, _)| [rect.w, rect.h])
            .collect::<Vec<_>>();
        (paragraph.extent().0, sides)
    };
    let [whole, less, more, next] = [36.0, 36.4, 36.75, 37.0].map(&mut seen);
    assert_eq!([whole.0, less.0], [more.0; 2]);
    assert!(more.0 < next.0, "{} and {}", more.0, next.0);
    assert_eq!(whole.1, less.1);
}

#[test]
fn a_text_fits_in_the_whole_pixels_that_it_takes() {
    let mut system = on_a_phone();
    let words = "AVATAR Tower fi mangue 1,299.00 crab (12) LTV “so” they";
    for from in 0..words.len() {
        let Some(text) = words.get(from..) else {
            continue;
        };
        let mut paragraph = system.paragraph(text, SNAPPED);
        let pixels = (paragraph.extent().0 * PHONE_SCALE - 0.001).ceil();
        for width in [pixels / PHONE_SCALE, paragraph.extent().0] {
            system.set_width(&mut paragraph, Some(width));
            assert_eq!(paragraph.rows(), 1, "{text} in {width}");
        }
    }
}

#[test]
fn letters_are_drawn_where_their_carets_are() {
    let mut system = on_a_phone();
    for text in ["AVATAR", "abc שלום 12", "سلام crab"] {
        let paragraph = system.paragraph(text, SNAPPED);
        system.leave_scene();
        let drawn = inks_at(PHONE_SCALE, &mut system, &paragraph, &mut Scene::new());
        for (rect, _) in drawn {
            let middle = rect.x + rect.w / 2.0;
            let at = system.position_at(&paragraph, middle, 1.0).byte;
            let near = system.caret(&paragraph, at.into())[0];
            assert!((near - middle).abs() < 14.0, "{text}: {middle} by {near}");
        }
    }
}

#[test]
fn rows_at_the_end_and_in_the_middle_start_at_a_whole_pixel() {
    let mut system = on_a_phone();
    for align in [Align::Center, Align::End] {
        let style = TextStyle {
            align,
            ..AS_TEXT_VIEW
        };
        let mut paragraph = system.paragraph("Tower and AVATAR, WiFi and LTV", style);
        for pixels in 200..260 {
            system.set_width(&mut paragraph, Some(pixels as f32 / PHONE_SCALE));
            for row in 0..paragraph.rows() {
                let middle = (row as f32 + 0.5) * paragraph.line_height();
                let start = system.position_at(&paragraph, -1.0, middle);
                let x = system.caret(&paragraph, start)[0] * PHONE_SCALE;
                assert!(is_whole(x), "row {row} at {x} in {pixels} pixels");
            }
        }
    }
}

#[test]
fn a_text_drawn_larger_than_it_is_laid_out_is_as_fine_as_any() {
    let mut system = on_a_phone();
    let mut sizes = |style: TextStyle| {
        system.leave_scene();
        let paragraph = system.paragraph("m", style);
        let larger = inks_at(
            PHONE_SCALE * 1.3,
            &mut system,
            &paragraph,
            &mut Scene::new(),
        );
        mask(larger[0].1).atlas
    };
    assert_eq!(sizes(SNAPPED), sizes(STYLE));
}

#[test]
fn a_new_scale_asks_for_whole_pixels_to_be_laid_out_again() {
    let mut system = TextSystem::new();
    system.paragraph("crab", STYLE);
    assert!(!system.set_scale(2.0));
    system.paragraph("crab", SNAPPED);
    assert!(system.set_scale(3.0));
    assert!(!system.set_scale(3.0), "the same one");
}

#[test]
fn letter_spacing_is_added_to_whole_letters() {
    let mut system = on_a_phone();
    let mut width = |letter_spacing: f32| {
        let style = TextStyle {
            letter_spacing,
            ..TextStyle {
                size: 16.0,
                ..SNAPPED
            }
        };
        system.paragraph("nnnn", style).extent().0
    };
    let (plain, spaced) = (width(0.0), width(0.5));
    assert!(
        (spaced - plain - 4.0 * 0.5).abs() < 0.001,
        "{plain}, {spaced}"
    );
}

#[test]
fn a_style_that_snaps_letters_changes_no_other() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let before = system.paragraph("Tower", STYLE);
    let before = (before.extent(), emitted(&mut system, &before, &mut scene));
    let snapped = system.paragraph("Tower", SNAPPED);
    emitted(&mut system, &snapped, &mut scene);
    let after = system.paragraph("Tower", STYLE);
    let after = (after.extent(), emitted(&mut system, &after, &mut scene));
    assert_eq!(before, after);
}
