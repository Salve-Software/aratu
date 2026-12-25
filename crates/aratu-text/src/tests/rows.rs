//! How tall rows are, and where the letters stand in them.

use aratu_fonts::Platform;
use aratu_scene::{Rgba, Scene};

use super::families::georgia;
use super::{STYLE, inks_at, with_every_font};
use crate::{Align, Span, TextStyle, TextSystem};

const PHONE_SCALE: f32 = 2.625;

fn in_whole_pixels() -> TextSystem {
    let mut system = TextSystem::new().with_platform(Platform {
        installed_fonts: Some(aratu_fonts::installed),
        has_whole_pixel_rows: true,
        ..Platform::default()
    });
    assert!(system.set_scale(PHONE_SCALE));
    system
}

fn natural(size: f32) -> TextStyle {
    TextStyle::new(size, Rgba::BLACK)
}

fn close_to(height: f32, wanted: f32) -> bool {
    (height - wanted).abs() < 0.001
}

#[test]
fn a_row_is_as_tall_as_its_font() {
    let mut system = with_every_font();
    let family = Some(georgia());
    for (size, of_system, of_georgia) in [(12.0, 14.1328, 13.6348), (17.0, 20.0215, 19.3159)] {
        let paragraph = system.paragraph("Low\ntide", natural(size));
        assert!(close_to(paragraph.line_height(), of_system));
        assert!(close_to(paragraph.extent().1, 2.0 * of_system));
        let style = TextStyle {
            family,
            ..natural(size)
        };
        let row = system.paragraph("Low", style).line_height();
        assert!(close_to(row, of_georgia), "{row} at {size}");
        assert_eq!(system.line_height(style), row);
    }
    assert_eq!(system.line_height(STYLE), 20.0);
}

#[test]
fn a_row_of_whole_pixels_has_each_side_rounded() {
    let mut system = in_whole_pixels();
    let style = TextStyle {
        family: Some(georgia()),
        ..natural(12.0)
    };
    let paragraph = system.paragraph("Low tide", style);
    let pixels = [paragraph.line_height(), paragraph.baseline()].map(|side| side * PHONE_SCALE);
    assert!(close_to(pixels[0], 29.0 + 7.0), "{pixels:?}");
    assert_eq!(pixels[1].round(), 29.0);
    for (written, wanted) in [(20.0, 53.0), (16.0, 42.0), (53.0 / PHONE_SCALE, 53.0)] {
        let line_height = Some(written);
        let row = system.line_height(TextStyle {
            line_height,
            ..style
        });
        assert!(close_to(row * PHONE_SCALE, wanted), "{written} is {row}");
    }
}

#[test]
fn a_letter_of_another_font_leaves_the_others_where_they_are() {
    let mut scene = Scene::new();
    for style in [STYLE, natural(16.0)] {
        let mut system = with_every_font();
        let plain = system.paragraph("Tide", style);
        let mixed = system.paragraph("Tide 潮 ש", style);
        assert_eq!(mixed.line_height(), plain.line_height());
        let plain = inks_at(3.0, &mut system, &plain, &mut scene);
        let mixed = inks_at(3.0, &mut system, &mixed, &mut scene);
        assert_eq!(mixed[..4], plain[..]);
    }
}

#[test]
fn rows_of_whole_pixels_have_room_for_every_font_of_the_text() {
    let mut system = in_whole_pixels();
    let mut row = |text: &str| system.paragraph(text, natural(16.0)).line_height();
    let (latin, kanji) = (row("Tide"), row("潮"));
    assert!(kanji > latin, "{kanji} and {latin}");
    assert_eq!(row("Tide\nand 潮"), kanji);
    assert_eq!(row("Tide"), latin);
}

#[test]
fn a_part_in_a_taller_font_makes_the_rows_taller() {
    let mut system = with_every_font();
    let georgia = TextStyle {
        family: Some(georgia()),
        ..natural(16.0)
    };
    let own = system.line_height(georgia);
    let mut paragraph = system.paragraph("Low tide", georgia);
    let code = Span {
        family: Some(&crate::FontFamily::MONOSPACED),
        ..Span::default()
    };
    let spans = vec![(4, Span::default()), (8, code)];
    system.set_spans(&mut paragraph, "Low tide", spans, georgia);
    let row = paragraph.line_height();
    assert!(row > own && row >= system.line_height(natural(16.0)));
}

#[test]
fn an_edit_that_brings_a_taller_font_changes_every_row() {
    let mut system = in_whole_pixels();
    let line = "It flows for about six hours and ebbs for about six more.\n";
    let text = line.repeat(20);
    let mut paragraph = system.paragraph(text.as_str(), natural(16.0));
    system.set_width(&mut paragraph, Some(200.0));
    let before = paragraph.line_height();
    paragraph.take_change();
    let edited = text.replacen("six", "潮", 1);
    system.set_text(&mut paragraph, edited.as_str());
    assert!(paragraph.line_height() > before);
    assert_eq!(paragraph.take_change(), crate::Change::All);
    system.set_text(&mut paragraph, text.as_str());
    assert_eq!(paragraph.line_height(), before);
}

#[test]
fn letters_stand_where_they_are_asked_to_in_a_taller_row() {
    let mut system = with_every_font();
    let natural = system.paragraph("Tide", natural(14.0));
    let mut baseline = |line_align| {
        let style = TextStyle {
            line_height: Some(20.0),
            line_align,
            ..natural.style()
        };
        system.paragraph("Tide", style).baseline()
    };
    let extra = 20.0 - natural.line_height();
    let parts = [(Align::Start, 0.0), (Align::Center, 0.5), (Align::End, 1.0)];
    for (align, part) in parts {
        let wanted = natural.baseline() + part * extra;
        assert!(close_to(baseline(align), wanted), "{align:?}");
    }
}

#[test]
fn rows_stand_where_they_are_asked_to_in_a_taller_box() {
    let mut system = with_every_font();
    let parts = [
        (Align::Start, 0.0),
        (Align::Center, 15.0),
        (Align::End, 30.0),
    ];
    for (vertical_align, top) in parts {
        let style = TextStyle {
            vertical_align,
            ..STYLE
        };
        let paragraph = system.paragraph("Low\ntide", style);
        assert_eq!(paragraph.top_in(70.0), top);
        assert_eq!(paragraph.top_in(30.0), 0.0, "it has no room");
    }
}
