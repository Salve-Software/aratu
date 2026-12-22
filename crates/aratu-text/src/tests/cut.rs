//! Texts cut to so many lines.

use aratu_scene::Scene;

use super::{STYLE, emitted};
use crate::{TextStyle, TextSystem};

#[test]
fn max_lines_cuts_wrapped_text_with_an_ellipsis() {
    let mut system = TextSystem::new();
    let style = TextStyle {
        max_lines: Some(2),
        ..STYLE
    };
    let mut paragraph = system.paragraph("one two three four five six seven", style);
    let (unwrapped, height) = paragraph.extent();

    system.set_width(&mut paragraph, Some(unwrapped / 3.0));

    let (width, cut) = paragraph.extent();
    assert_eq!(cut, 2.0 * height, "two lines");
    assert!(width <= unwrapped / 3.0, "{width} fits");
    let lines = &paragraph.lines;
    assert!(lines.ellipsized());
}

#[test]
fn max_lines_counts_lines_made_by_line_endings() {
    let mut system = TextSystem::new();
    let style = TextStyle {
        max_lines: Some(2),
        ..STYLE
    };

    let paragraph = system.paragraph("a\nb\nc", style);

    assert_eq!(paragraph.extent().1, 40.0, "two lines of 20");
    let lines = &paragraph.lines;
    assert!(lines.ellipsized());
}

#[test]
fn text_that_fits_in_its_lines_has_no_ellipsis() {
    let mut system = TextSystem::new();
    let style = TextStyle {
        max_lines: Some(1),
        ..STYLE
    };
    let mut paragraph = system.paragraph("short", style);
    let plain = system.paragraph("short", STYLE);

    system.set_width(&mut paragraph, Some(200.0));

    assert_eq!(paragraph.extent(), plain.extent());
    let lines = &paragraph.lines;
    assert!(!lines.ellipsized());
}

#[test]
fn a_single_line_cut_ends_with_one_more_glyph_than_it_keeps() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let style = TextStyle {
        max_lines: Some(1),
        ..STYLE
    };
    let mut paragraph = system.paragraph("abcdefghij", style);
    let (unwrapped, _) = paragraph.extent();

    system.set_width(&mut paragraph, Some(unwrapped / 2.0));

    let glyphs = emitted(&mut system, &paragraph, &mut scene);
    assert!(
        glyphs.len() > 1 && glyphs.len() < 10,
        "{} glyphs",
        glyphs.len()
    );
    assert!(paragraph.extent().0 <= unwrapped / 2.0);
}
