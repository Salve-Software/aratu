//! Rows chosen together, as in a `TextView`.

use super::{AS_TEXT_VIEW, STYLE, with_every_font};
use crate::{LineBreaks, Paragraph, TextStyle, TextSystem};

const OPTIMAL: TextStyle = TextStyle {
    line_breaks: LineBreaks::Optimal,
    ..STYLE
};
const WORDS: [&str; 12] = [
    "crab",
    "the",
    "a",
    "mangroves",
    "tide,",
    "é",
    "漢字",
    "(mud)",
    "well-known",
    "internationally",
    "שלום",
    "🦀",
];

fn random(mut seed: u32) -> impl FnMut(usize) -> usize {
    move |below| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    }
}

fn rows_of(paragraph: &Paragraph) -> Vec<&str> {
    let text = paragraph.text();
    let starts: Vec<usize> = paragraph.lines.row_starts().chain([text.len()]).collect();
    starts.windows(2).map(|row| &text[row[0]..row[1]]).collect()
}

fn broken<'a>(system: &mut TextSystem, paragraph: &'a mut Paragraph, width: f32) -> Vec<&'a str> {
    system.set_width(paragraph, Some(width));
    rows_of(paragraph)
}

#[test]
fn rows_chosen_together_leave_less_room_than_one_after_the_other() {
    let mut system = with_every_font();
    let mut next = random(3);
    let mut better = 0;
    for _ in 0..300 {
        let words: Vec<&str> = (0..8 + next(30)).map(|_| WORDS[next(8)]).collect();
        let text = words.join(" ");
        let width = 80.0 + next(160) as f32;
        let mut cost = |style: TextStyle| {
            let mut paragraph = system.paragraph(&text, style);
            let rows = broken(&mut system, &mut paragraph, width);
            assert_eq!(rows.concat(), text);
            let widths = rows
                .iter()
                .map(|row| system.measure(row.trim_end(), style, None).0);
            let left: Vec<f32> = widths.map(|taken| width - taken).collect();
            assert!(left.iter().all(|left| *left > -0.01), "{left:?} in {width}");
            let last = left.len() - 1;
            let squares: f32 = left[..last].iter().map(|left| left * left).sum();
            squares + left.len() as f32 * style.size * width
        };
        let [greedy, optimal] = [STYLE, OPTIMAL].map(&mut cost);
        assert!(optimal <= greedy + 0.1, "{optimal} and {greedy}: {text}");
        better += usize::from(optimal < greedy - 0.1);
    }
    assert!(better > 80, "{better} of 300 better");
}

#[test]
fn two_rows_are_broken_at_the_same_word_either_way() {
    let mut system = with_every_font();
    let mut next = random(5);
    let mut seen = 0;
    for _ in 0..2_000 {
        let words: Vec<&str> = (0..2 + next(9)).map(|_| WORDS[next(8)]).collect();
        let text = words.join(" ");
        let width = 80.0 + next(160) as f32;
        let mut plain = system.paragraph(&text, STYLE);
        if broken(&mut system, &mut plain, width).len() == 2 {
            seen += 1;
            let mut other = system.paragraph(&text, OPTIMAL);
            let rows = broken(&mut system, &mut other, width);
            assert_eq!(rows, rows_of(&plain));
        }
    }
    assert!(seen > 300, "{seen}");
}

#[test]
fn no_word_is_broken_at_its_hyphens() {
    let mut system = TextSystem::new();
    for (text, wanted) in [
        ("a well-known crab", vec!["a ", "well-known ", "crab"]),
        ("a 1–2 mangrove", vec!["a 1–2 ", "mangrove"]),
        ("a mud- mangrove", vec!["a mud- ", "mangrove"]),
        ("a mangrove-", vec!["a ", "mangrove-"]),
    ] {
        let mut paragraph = system.paragraph(text, OPTIMAL);
        let width = paragraph.min_width();
        assert_eq!(broken(&mut system, &mut paragraph, width), wanted);
    }
    let mut plain = system.paragraph("a well-known crab", STYLE);
    let width = plain.min_width();
    let rows = broken(&mut system, &mut plain, width);
    assert_eq!(rows, ["a ", "well-", "known ", "crab"]);
}

#[test]
fn a_word_wider_than_a_row_is_broken_between_its_letters() {
    let mut system = with_every_font();
    let long = "e\u{301}".repeat(200);
    for word in [
        "internationalization",
        "漢字漢字漢字",
        "שלוםשלוםשלום",
        &long,
    ] {
        let text = format!("a {word} b");
        for style in [OPTIMAL, AS_TEXT_VIEW] {
            let mut paragraph = system.paragraph(&text, style);
            for width in (12..60).map(|width| width as f32) {
                let rows = broken(&mut system, &mut paragraph, width);
                assert_eq!(rows.concat(), text);
                for row in rows {
                    let (taken, _) = system.measure(row.trim_end(), style, None);
                    let is_letter = row.trim_end().chars().filter(|c| *c != '\u{301}').count() < 2;
                    assert!(taken <= width + 0.01 || is_letter, "{row} in {width}");
                    assert!(!row.starts_with('\u{301}'), "an accent by itself");
                }
            }
        }
    }
}

#[test]
fn a_text_that_wraps_takes_all_the_width_that_it_is_given() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("one two three four five six seven", OPTIMAL);
    let (whole, height) = paragraph.extent();
    for (room, wanted) in [
        (whole + 9.0, whole),
        (whole, whole),
        (100.0, 100.0),
        (70.5, 70.5),
    ] {
        paragraph.take_change();
        let measured = system.size_at(&mut paragraph, Some(room));
        system.set_width(&mut paragraph, Some(room));
        assert_eq!(measured, paragraph.extent(), "in {room}");
        assert_eq!(measured.0, wanted, "in {room}");
        let rows = measured.1 / height;
        system.set_width(&mut paragraph, Some(measured.0));
        assert_eq!(paragraph.rows() as f32, rows, "in what it took");
    }
}

#[test]
fn a_cut_text_keeps_the_space_before_its_ellipsis() {
    let mut system = TextSystem::new();
    let cut_at = |system: &mut TextSystem, style: TextStyle| {
        let style = TextStyle {
            max_lines: Some(1),
            ..style
        };
        let (width, _) = system.measure("The quick …", style, None);
        let mut paragraph = system.paragraph("The quick mangrove", style);
        system.set_width(&mut paragraph, Some(width + 1.0));
        paragraph.lines.row_lengths().next()
    };
    assert_eq!(cut_at(&mut system, OPTIMAL), Some("The quick ".len()));
    assert_eq!(cut_at(&mut system, STYLE), Some("The quick".len()));
}

#[test]
fn the_rows_before_a_cut_are_those_of_the_whole_text() {
    let mut system = with_every_font();
    let mut next = random(7);
    for _ in 0..200 {
        let words: Vec<&str> = (0..40).map(|_| WORDS[next(WORDS.len())]).collect();
        let (text, width) = (words.join(" "), 90.0 + next(150) as f32);
        let mut whole = system.paragraph(&text, OPTIMAL);
        let rows = broken(&mut system, &mut whole, width);
        for most in 2..5.min(rows.len()) {
            let style = TextStyle {
                max_lines: Some(most as u32),
                ..OPTIMAL
            };
            let mut cut = system.paragraph(&text, style);
            let kept = broken(&mut system, &mut cut, width);
            assert_eq!(kept.len(), most);
            assert_eq!(kept[..most - 1], rows[..most - 1]);
        }
    }
}

#[test]
fn a_line_with_tabs_is_broken_one_row_after_the_other() {
    let mut system = TextSystem::new();
    let text = "one\ttwo three four five six seven eight nine ten eleven twelve";
    for width in (100..200).step_by(7).map(|width| width as f32) {
        let mut paragraphs = [STYLE, OPTIMAL].map(|style| system.paragraph(text, style));
        let [plain, other] = paragraphs
            .each_mut()
            .map(|paragraph| broken(&mut system, paragraph, width));
        assert_eq!(plain, other);
    }
}

#[test]
fn rows_hold_only_at_widths_that_give_the_same_ones() {
    let mut system = with_every_font();
    let mut next = random(9);
    let mut held = 0;
    for round in 0..300 {
        let words: Vec<&str> = (0..=next(24)).map(|_| WORDS[next(WORDS.len())]).collect();
        let text = words.join([" ", "", "  ", "\n"][next(4)]);
        let max_lines = [None, Some(2), Some(3)][round % 3];
        let style = TextStyle {
            max_lines,
            ..[OPTIMAL, AS_TEXT_VIEW][round % 2]
        };
        let mut lines_at = |width: f32| {
            let mut paragraph = system.paragraph(&text, style);
            system.set_width(&mut paragraph, Some(width));
            paragraph.lines
        };
        let width = next(2_400) as f32 / 8.0;
        let lines = lines_at(width);
        assert!(lines_at(width).same_rows(&lines));
        for other in (0..12).map(|_| next(2_400) as f32 / 8.0) {
            if lines.is_valid_at(other) {
                held += 1;
                assert!(
                    lines_at(other).same_rows(&lines),
                    "{text:?} in {width}, {other}"
                );
            }
        }
    }
    assert!(held > 100, "{held}");
}
