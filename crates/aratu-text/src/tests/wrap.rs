use aratu_fonts::Platform;
use aratu_scene::Scene;

use super::{STYLE, emitted, with_every_font};
use crate::{TextStyle, TextSystem};

#[test]
fn the_narrowest_width_is_the_widest_word() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("a wide crab", STYLE);
    let (wide, _) = system.measure("wide", STYLE, None);
    let (crab, _) = system.measure("crab", STYLE, None);

    let narrowest = paragraph.min_width();
    system.set_width(&mut paragraph, Some(narrowest));

    assert_eq!(narrowest, wide.max(crab));
    assert_eq!(
        paragraph.extent().1,
        60.0,
        "one word a line, \"a wide\" does not fit"
    );
}

#[test]
fn a_dictionary_lets_a_text_without_spaces_be_as_narrow_as_its_words() {
    let mut system = TextSystem::new().with_platform(Platform {
        line_breaks: Some(|line| line.match_indices("ไทย").map(|(at, _)| at).collect()),
        ..Platform::default()
    });
    let mut paragraph = system.paragraph("ภาษาไทยไทย", STYLE);
    let words = ["ภาษา", "ไทย"].map(|word| system.measure(word, STYLE, None).0);

    let narrowest = paragraph.min_width();
    system.set_width(&mut paragraph, Some(narrowest));

    assert_eq!(narrowest, words[0].max(words[1]));
    assert_eq!(paragraph.extent().1, 60.0, "one word a line");
}

#[test]
fn right_to_left_text_also_reports_its_widest_word() {
    let mut system = with_every_font();
    let paragraph = system.paragraph("שלום עולם", STYLE);

    let narrowest = paragraph.min_width();
    assert!(
        narrowest > 0.0 && narrowest < paragraph.extent().0,
        "{narrowest}"
    );
}

#[test]
fn rows_are_told_to_hold_at_the_widths_that_give_the_same_ones() {
    let words = [
        "crab",
        "mangroves",
        "é",
        "漢字",
        "->",
        "well-known",
        " ",
        "\n",
        "🦀",
    ];
    let mut system = with_every_font();
    let mut seed = 5_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    let mut seen = [0, 0];
    for round in 0..400 {
        let parts = (0..=next(24)).map(|_| words[next(words.len())]);
        let text = parts.collect::<Vec<_>>().join([" ", ""][round % 2]);
        let max_lines = [None, None, Some(2)][round % 3];
        let style = TextStyle { max_lines, ..STYLE };
        let mut broken = |width: f32| {
            let mut paragraph = system.paragraph(&text, style);
            system.set_width(&mut paragraph, Some(width));
            paragraph.lines
        };
        let width = next(2_400) as f32 / 8.0;
        let lines = broken(width);
        let taken = lines.width().ceil();
        if max_lines.is_none() && taken <= width {
            assert!(
                lines.is_valid_at(taken),
                "{text:?} in {width}, as wide as {taken}"
            );
        }
        for _ in 0..12 {
            let other = next(2_400) as f32 / 8.0;
            let holds = lines.is_valid_at(other);
            let same = broken(other).same_rows(&lines);
            seen[usize::from(holds)] += 1;
            let every_glyph_fits = width.min(other) > 30.0;
            let exact = every_glyph_fits && max_lines.is_none();
            let is_right = if exact { holds == same } else { same || !holds };
            assert!(
                is_right,
                "{text:?} in {width} and in {other}, {max_lines:?}: {same}"
            );
        }
    }
    assert!(seen.iter().all(|times| *times > 500), "{seen:?}");
}

#[test]
fn a_size_in_a_width_is_told_without_moving_the_rows() {
    let mut system = TextSystem::new();
    let text = "one two three four five six seven eight\nnine ten";
    for max_lines in [None, Some(1), Some(3)] {
        let style = TextStyle { max_lines, ..STYLE };
        let mut asked = system.paragraph(text, style);
        system.set_width(&mut asked, Some(120.0));
        asked.take_change();
        let rows = asked.rows();
        for width in [None, Some(60.0), Some(200.0), None, Some(60.0), Some(120.0)] {
            let mut broken = system.paragraph(text, style);
            system.set_width(&mut broken, width);
            let size = system.size_at(&mut asked, width);
            assert_eq!(size, broken.extent(), "{max_lines:?} rows in {width:?}");
        }
        assert_eq!(asked.rows(), rows, "still broken at 120 points");
    }
}

#[test]
fn a_width_the_lines_fit_in_keeps_the_unwrapped_layout() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut paragraph = system.paragraph("one two", STYLE);
    let (unwrapped, height) = paragraph.extent();
    let before = emitted(&mut system, &paragraph, &mut scene);

    system.set_width(&mut paragraph, Some(unwrapped.ceil()));

    let lines = &paragraph.lines;
    assert!(lines.is_valid_at(unwrapped.ceil()), "not broken again");
    assert_eq!(paragraph.extent(), (unwrapped, height));
    assert_eq!(emitted(&mut system, &paragraph, &mut scene), before);
}

#[test]
fn a_letter_stays_in_the_row_of_its_accent() {
    let mut system = TextSystem::new();
    let text = "b\u{301}".repeat(12);
    let mut paragraph = system.paragraph(&text, STYLE);
    for width in 1..60 {
        system.set_width(&mut paragraph, Some(width as f32));
        for row in 0..paragraph.rows() {
            let middle = (row as f32 + 0.5) * paragraph.line_height();
            let start = system.position_at(&paragraph, -1.0, middle).byte;
            assert_eq!(start % "b\u{301}".len(), 0, "row {row} in {width} points");
        }
    }
}

#[test]
fn a_word_longer_than_any_row_is_shaped_in_parts() {
    let mut system = TextSystem::new();
    let text = format!("before {} after", "w".repeat(20_000));
    let mut paragraph = system.paragraph(&text, STYLE);
    let letter = system.measure("w", STYLE, None).0;
    system.set_width(&mut paragraph, Some(letter * 10.5));

    assert_eq!(paragraph.rows(), 1 + 2_000 + 1, "ten letters in each row");
    assert_eq!(paragraph.min_width(), letter * 20_000.0);
    let longest = system.typesetter.get_mut().words.longest();
    assert!(longest <= 256, "{longest} glyphs");
}

#[test]
fn widening_a_wrapped_paragraph_restores_its_lines() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("one two three", STYLE);
    let (unwrapped, height) = paragraph.extent();

    system.set_width(&mut paragraph, Some(unwrapped / 2.0));
    assert!(paragraph.extent().1 > height, "wrapped");
    system.set_width(&mut paragraph, Some(unwrapped + 10.0));

    assert_eq!(paragraph.extent(), (unwrapped, height));
}

#[test]
fn new_text_wraps_at_the_width_already_set() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("one two", STYLE);
    let (pair, height) = paragraph.extent();
    system.set_width(&mut paragraph, Some(pair.ceil()));

    system.set_text(&mut paragraph, "one two one two");

    let (width, wrapped) = paragraph.extent();
    assert!(width <= pair.ceil(), "{width} fits in {pair}");
    assert!(wrapped > height, "{wrapped} is more than one line");
}

#[test]
fn longer_text_measures_wider_and_one_line_is_one_line_height() {
    let mut system = TextSystem::new();

    let (short, height) = system.measure("Hi", STYLE, None);
    let (long, _) = system.measure("Hi there, crab", STYLE, None);

    assert!(short > 0.0 && long > short, "{short} then {long}");
    assert_eq!(height, 20.0);
}

#[test]
fn text_wraps_at_the_given_width() {
    let mut system = TextSystem::new();
    let (full, _) = system.measure("one two three four", STYLE, None);

    let (width, height) = system.measure("one two three four", STYLE, Some(full / 2.0));

    assert!(width <= full / 2.0, "{width} of {full}");
    assert!(height >= 40.0, "at least two lines, got {height}");
}
