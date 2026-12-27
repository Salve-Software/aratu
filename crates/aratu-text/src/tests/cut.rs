use aratu_scene::Scene;

use super::{STYLE, emitted};
use crate::{LineBreaks, TextStyle, TextSystem};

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

#[test]
fn a_cut_text_looks_the_same_in_the_width_it_takes() {
    let mut system = TextSystem::new();
    let text = "sideways again and again, until the tide is back\nand it goes out";
    for max_lines in 1..=3 {
        let style = TextStyle {
            max_lines: Some(max_lines),
            ..STYLE
        };
        let mut paragraph = system.paragraph(text, style);
        let mut rows_in = |width: f32| {
            system.set_width(&mut paragraph, Some(width));
            let rows: Vec<usize> = paragraph.lines.row_lengths().collect();
            (paragraph.extent().0, rows)
        };
        for room in (60..400).map(|half| half as f32 / 2.0) {
            let (taken, rows) = rows_in(room);
            assert_eq!(rows_in(taken), (taken, rows), "{taken} of {room} points");
        }
    }
}

#[test]
fn the_last_line_holds_all_the_letters_that_fit_before_the_ellipsis() {
    let mut system = TextSystem::new();
    let style = TextStyle {
        max_lines: Some(1),
        ..STYLE
    };
    let text = "a sidewaysagainandagain";
    let mut paragraph = system.paragraph(text, style);
    let (whole, _) = paragraph.extent();

    system.set_width(&mut paragraph, Some(whole - 1.0));

    let kept = paragraph.lines.row_lengths().next().expect("a row");
    assert!(kept > text.len() - 5, "{kept} letters of {}", text.len());
}

#[test]
fn a_text_cut_with_no_ellipsis_has_the_rows_it_would_have_had() {
    let mut system = TextSystem::new();
    let text = "sideways again and again, until the tide is back\nand it goes out";
    let mut rows_of = |max_lines: Option<u32>, line_breaks: LineBreaks, width: f32| {
        let style = TextStyle {
            max_lines,
            has_ellipsis: false,
            line_breaks,
            ..STYLE
        };
        let mut paragraph = system.paragraph(text, style);
        system.set_width(&mut paragraph, Some(width));
        assert!(!paragraph.lines.ellipsized());
        paragraph.lines.row_lengths().collect::<Vec<_>>()
    };
    for line_breaks in [LineBreaks::Greedy, LineBreaks::Optimal] {
        for width in (30..400).step_by(7).map(|width| width as f32) {
            let whole = rows_of(None, line_breaks, width);
            for most in 1..=4 {
                let kept = whole.len().min(most);
                let cut = rows_of(Some(most as u32), line_breaks, width);
                assert_eq!(cut, whole[..kept], "{most} rows in {width} points");
            }
        }
    }
}

#[test]
fn rows_that_are_cut_away_are_never_made() {
    let mut system = TextSystem::new();
    let text = "crab ".repeat(4_000);
    for (max_lines, has_ellipsis) in [(1, true), (2, true), (3, true), (1, false), (3, false)] {
        let style = TextStyle {
            max_lines: Some(max_lines),
            has_ellipsis,
            ..STYLE
        };
        let mut paragraph = system.paragraph(&text, style);
        let before = paragraph.heap_size();
        system.set_width(&mut paragraph, Some(100.0));
        let grown = paragraph.heap_size() - before;
        assert!(grown < 200, "{grown} bytes for {max_lines} rows");
    }
}

#[test]
fn a_paragraph_tells_where_its_text_is_cut() {
    let mut system = TextSystem::new();
    let mut shown_of = |text: &str, max_lines, has_ellipsis, room| {
        let style = TextStyle {
            max_lines,
            has_ellipsis,
            ..STYLE
        };
        let mut paragraph = system.paragraph(text, style);
        system.set_width(&mut paragraph, room);
        paragraph.cut_at().map(|end| text[..end].to_owned())
    };
    assert_eq!(shown_of("low at six", None, true, Some(30.0)), None);
    assert_eq!(shown_of("low at six  ", Some(1), true, None), None);
    assert_eq!(
        shown_of("low\nat six", Some(1), true, None).as_deref(),
        Some("low")
    );
    assert_eq!(
        shown_of("low\nat six", Some(1), false, None).as_deref(),
        Some("low")
    );
    let shown = shown_of("sidewaysagainandagain", Some(1), true, Some(60.0));
    let shown = shown.expect("a text that is too long");
    assert!(
        shown.len() > 2 && "sidewaysagainandagain".starts_with(&shown),
        "{shown}"
    );
    assert_eq!(shown_of("", Some(1), true, None), None);
}
