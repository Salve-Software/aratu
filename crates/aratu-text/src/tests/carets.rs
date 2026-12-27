use aratu_scene::Rect;
use unicode_segmentation::UnicodeSegmentation;

use super::{STYLE, with_every_font};
use crate::typesetter::SHAPERS;
use crate::{Align, TextStyle, TextSystem};

#[test]
fn a_caret_stands_between_the_glyphs_around_its_byte() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph("crab", STYLE);
    let (width, _) = paragraph.extent();
    let (cr, _) = system.measure("cr", STYLE, None);
    let caret = |byte: usize| system.caret(&paragraph, byte.into());

    let middle = caret(2);

    assert_eq!(caret(0), [0.0, 0.0, 20.0]);
    assert!(
        (middle[0] - cr).abs() < 0.5,
        "{middle:?} against {cr}, give or take the kerning of r and a"
    );
    assert!((caret(4)[0] - width).abs() < 0.01, "at the end");
}

#[test]
fn an_empty_paragraph_has_a_caret_at_its_start() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph("", STYLE);
    assert_eq!(system.caret(&paragraph, 0.into()), [0.0, 0.0, 20.0]);
    assert_eq!(system.position_at(&paragraph, 50.0, 50.0), 0.into());
}

#[test]
fn a_point_maps_to_the_nearest_byte_and_back() {
    let mut system = TextSystem::new();
    let paragraph = system.paragraph("crab", STYLE);
    let [x, _, _] = system.caret(&paragraph, 2.into());
    let at = |x: f32| system.position_at(&paragraph, x, 10.0).byte;

    assert_eq!((at(x + 0.5), at(x - 0.5)), (2, 2));
    assert_eq!((at(-5.0), at(500.0)), (0, 4));
}

#[test]
fn carets_follow_the_rows_a_text_wraps_into() {
    let mut system = TextSystem::new();
    let text = "one two three";
    let mut paragraph = system.paragraph(text, STYLE);
    let (wide, _) = system.measure("one two", STYLE, None);
    system.set_width(&mut paragraph, Some(wide + 1.0));
    let caret = |byte: usize| system.caret(&paragraph, byte.into());

    assert_eq!(caret(7)[1], 0.0, "after the last letter of the first row");
    assert!((caret(7)[0] - wide).abs() < 0.5);
    assert_eq!(caret(8), [0.0, 20.0, 20.0], "past the blank it broke at");
    let end = system.position_at(&paragraph, f32::MAX, 5.0);
    assert_eq!(end, 7.into(), "the blank is after the end of the row");
    assert_eq!(system.position_at(&paragraph, -1.0, 25.0), 8.into());
    assert_eq!(
        system.position_at(&paragraph, 0.0, 900.0).byte,
        8,
        "the last row"
    );
}

#[test]
fn a_word_broken_in_two_has_a_caret_on_either_row_at_the_break() {
    let mut system = TextSystem::new();
    let text = "wwwwwwww";
    let mut paragraph = system.paragraph(text, STYLE);
    let (half, _) = system.measure("wwww", STYLE, None);
    system.set_width(&mut paragraph, Some(half + 1.0));

    let end = system.position_at(&paragraph, f32::MAX, 5.0);
    assert_eq!((end.byte, end.upstream), (4, true));
    let [x, top, _] = system.caret(&paragraph, end);
    assert!(
        (x - half).abs() < 0.01 && top == 0.0,
        "{x} on the first row"
    );
    assert_eq!(system.caret(&paragraph, 4.into()), [0.0, 20.0, 20.0]);
}

#[test]
fn lines_of_the_text_have_carets_even_when_empty() {
    let mut system = with_every_font();
    for text in ["ab\n\ncd\n", "ab\r\n\r\ncd\r\n", "אב\n\nגד\n"] {
        let paragraph = system.paragraph(text, STYLE);
        let after = text.match_indices('\n').map(|(at, _)| at + 1);
        let starts: Vec<usize> = std::iter::once(0).chain(after).collect();
        assert_eq!(starts.len(), 4, "{text:?}");
        for (row, start) in starts.into_iter().enumerate() {
            let [_, top, height] = system.caret(&paragraph, start.into());
            assert_eq!((top, height), (20.0 * row as f32, 20.0), "{text:?}, {row}");
            let found = system.position_at(&paragraph, 0.0, top + 10.0);
            let [_, back, _] = system.caret(&paragraph, found);
            assert_eq!(back, top, "{text:?}: {found:?} is on the row");
        }
    }
}

#[test]
fn a_highlight_covers_the_bytes_between_two_carets() {
    let mut system = TextSystem::new();
    let text = "hello crab";
    let paragraph = system.paragraph(text, STYLE);
    let [from, to] = [6, 10].map(|byte: usize| system.caret(&paragraph, byte.into())[0]);
    let mut rects = Vec::new();

    system.highlight(&paragraph, 6..10, |rect| rects.push(rect));
    system.highlight(&paragraph, 3..3, |_| panic!("nothing is in it"));

    assert_eq!(rects, [Rect::new(from, 0.0, to - from, 20.0)]);
}

#[test]
fn a_highlight_goes_to_the_edge_on_rows_it_goes_past() {
    let mut system = TextSystem::new();
    let text = "one two three\n\nfour";
    let mut paragraph = system.paragraph(text, STYLE);
    let (wide, _) = system.measure("one two", STYLE, None);
    system.set_width(&mut paragraph, Some(wide + 1.0));
    let mut rects = Vec::new();

    system.highlight(&paragraph, 4..17, |rect| rects.push(rect));

    let [from, _, _] = system.caret(&paragraph, 4.into());
    let [to, _, _] = system.caret(&paragraph, 17.into());
    let edge = wide + 1.0;
    let rows = [
        Rect::new(from, 0.0, edge - from, 20.0),
        Rect::new(0.0, 20.0, edge, 20.0),
        Rect::new(0.0, 40.0, edge, 20.0),
        Rect::new(0.0, 60.0, to, 20.0),
    ];
    assert_eq!(rects, rows);
}

#[test]
fn a_highlight_takes_a_shaper_only_for_the_rows_that_it_ends_in() {
    let mut system = TextSystem::new();
    let text = "word ".repeat(100);
    let mut paragraph = system.paragraph(&text, STYLE);
    system.set_width(&mut paragraph, Some(100.0));
    let (mut rows, before) = (0, SHAPERS.get());
    system.highlight(&paragraph, 2..text.len() - 2, |_| rows += 1);
    assert!(rows > 10, "{rows}");
    assert_eq!(SHAPERS.get() - before, 2);
}

#[test]
fn a_letter_of_several_bytes_has_no_caret_inside() {
    let mut system = with_every_font();
    let text = "ae\u{301}👨‍👩‍👧b";
    let paragraph = system.paragraph(text, STYLE);
    let bounds: Vec<usize> = text.grapheme_indices(true).map(|(at, _)| at).collect();
    let carets: Vec<f32> = bounds
        .iter()
        .map(|at| system.caret(&paragraph, (*at).into())[0])
        .collect();
    assert!(
        carets.windows(2).all(|pair| pair[0] < pair[1]),
        "{carets:?}"
    );
    for x in 0..80 {
        let found = system.position_at(&paragraph, x as f32, 5.0).byte;
        assert!(bounds.contains(&found) || found == text.len(), "{found}");
    }
}

#[test]
fn every_caret_is_found_again_where_it_stands() {
    let mut system = with_every_font();
    let words = [
        "crab",
        "a",
        "mangrove",
        "é",
        "漢字かな",
        "->",
        " ",
        "\n",
        "wwwwwwwwwwww",
    ];
    let mut seed = 7_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    for round in 0..300 {
        let parts = (0..=next(14)).map(|_| words[next(words.len())]);
        let text = parts.collect::<Vec<_>>().join([" ", ""][next(2)]);
        let style = TextStyle {
            align: [Align::Start, Align::Center, Align::End][next(3)],
            justifies: next(2) == 1,
            ..STYLE
        };
        let mut paragraph = system.paragraph(&text, style);
        system.set_width(&mut paragraph, Some(30.0 + next(140) as f32));

        let bounds = text.grapheme_indices(true).map(|(at, _)| at);
        let mut last = [-1.0_f32; 2];
        for byte in bounds.chain([text.len()]) {
            let [x, top, height] = system.caret(&paragraph, byte.into());
            assert!(
                [top, x] >= last,
                "round {round}: {text:?} goes back at {byte}"
            );
            last = [top, x];
            let found = system.position_at(&paragraph, x, top + height / 2.0);
            let again = system.caret(&paragraph, found);
            assert!(
                again[1] == top && (again[0] - x).abs() < 0.01,
                "round {round}: {text:?}, {byte} is found at {found:?}"
            );
        }
    }
}
