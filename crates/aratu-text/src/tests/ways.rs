use std::ops::Range;

use aratu_scene::{GlyphStyle, Rect, Scene};
use unicode_segmentation::UnicodeSegmentation;

use super::{STYLE, emitted, glyphs, with_every_font};
use crate::{Align, Paragraph, Position, TextStyle, TextSystem};

fn letters(system: &TextSystem, paragraph: &Paragraph) -> Vec<(String, [f32; 2])> {
    let letter = |(at, letter): (usize, &str)| {
        let before = system.caret(paragraph, at.into())[0];
        let end = Position {
            byte: at + letter.len(),
            upstream: true,
        };
        let after = system.caret(paragraph, end)[0];
        (letter.to_owned(), [before.min(after), before.max(after)])
    };
    let letters = paragraph.text().grapheme_indices(true);
    letters.map(letter).collect()
}

pub(super) fn seen(system: &TextSystem, paragraph: &Paragraph) -> String {
    let mut letters = letters(system, paragraph);
    letters.sort_by(|(_, one), (_, other)| one[0].total_cmp(&other[0]));
    letters.into_iter().map(|(letter, _)| letter).collect()
}

#[test]
fn text_that_runs_right_to_left_is_seen_from_the_right() {
    let mut system = with_every_font();
    for (text, shown) in [
        ("שלום עולם", "םלוע םולש"),
        ("abc שלום xyz", "abc םולש xyz"),
        ("שלום abc עולם", "םלוע abc םולש"),
        ("עולה 120 שקל", "לקש 120 הלוע"),
        ("a (שלום) b", "a (םולש) b"),
        ("abc", "abc"),
    ] {
        let paragraph = system.paragraph(text, STYLE);
        assert_eq!(seen(&system, &paragraph), shown);
        let whole: f32 = (letters(&system, &paragraph).iter())
            .map(|(_, [from, to])| to - from)
            .sum();
        let (width, _) = paragraph.extent();
        assert!((whole - width).abs() < 0.05, "{text}: {whole} of {width}");
    }
}

#[test]
fn glyphs_are_drawn_where_their_carets_are() {
    let mut system = with_every_font();
    let text = "abc שלום 12";
    let paragraph = system.paragraph(text, STYLE);
    let drawn = glyphs(&mut system, &mut Scene::new(), text);
    let letters = letters(&system, &paragraph);
    let shown: Vec<_> = (letters.iter())
        .filter(|(letter, _)| letter != " ")
        .collect();
    assert_eq!(drawn.len(), shown.len());
    for (letter, [from, to]) in shown {
        let within = |(rect, _): &&(Rect, GlyphStyle)| {
            let middle = rect.x + rect.w / 2.0;
            *from < middle && middle < *to
        };
        assert_eq!(drawn.iter().filter(within).count(), 1, "{letter}");
    }
}

#[test]
fn a_line_starts_where_its_first_letter_runs_from() {
    let mut system = with_every_font();
    let text = "שלום עולם\nabc";
    for (align, hebrew, latin) in [
        (Align::Start, 1.0, 0.0),
        (Align::Center, 0.5, 0.5),
        (Align::End, 0.0, 1.0),
    ] {
        let mut paragraph = system.paragraph(text, TextStyle { align, ..STYLE });
        system.set_width(&mut paragraph, Some(200.0));
        assert_eq!(paragraph.alignment_width(), Some(200.0));
        for (line, room) in [("שלום עולם", hebrew), ("abc", latin)] {
            let from = text.find(line).expect("a line of it");
            let width = system.measure(line, STYLE, None).0;
            let letters = letters(&system, &paragraph);
            let count = text[..from].graphemes(true).count();
            let letters = &letters[count..][..line.graphemes(true).count()];
            let left = letters.iter().map(|(_, [from, _])| *from);
            let left = left.fold(f32::INFINITY, f32::min);
            let wanted = (200.0 - width) * room;
            assert!((left - wanted).abs() < 0.05, "{line} {align:?}: {left}");
        }
    }
}

#[test]
fn each_line_starts_at_the_right_in_what_runs_from_there() {
    let mut system = with_every_font();
    for text in ["שלום עולם", "abc", "+55 11"] {
        let width = system.measure(text, STYLE, None).0;
        for (align, before) in [(Align::Start, 1.0), (Align::Center, 0.5), (Align::End, 0.0)] {
            let mut paragraph = system.paragraph(text, TextStyle { align, ..STYLE });
            system.mirror(&mut paragraph, true);
            system.set_width(&mut paragraph, Some(200.0));
            assert_eq!(paragraph.alignment_width(), Some(200.0));
            let left = letters(&system, &paragraph);
            let left = left.iter().map(|(_, [from, _])| *from);
            let left = left.fold(f32::INFINITY, f32::min);
            let wanted = (200.0 - width) * before;
            assert!((left - wanted).abs() < 0.05, "{text} {align:?}: {left}");
        }
    }
}

#[test]
fn a_sentence_that_begins_with_a_name_in_other_letters_keeps_its_own_way() {
    let mut system = with_every_font();
    for (text, shown, mirrored) in [
        ("Tide עולה כאן", "Tide ןאכ הלוע", "ןאכ הלוע Tide"),
        ("5 שקל", "לקש 5", "לקש 5"),
        ("Hi from דן now", "Hi from ןד now", "Hi from ןד now"),
        (
            "+55 (11) 9999-0000",
            "+55 (11) 9999-0000",
            "+55 (11) 9999-0000",
        ),
        ("Hello!", "Hello!", "Hello!"),
    ] {
        let mut paragraph = system.paragraph(text, STYLE);
        assert_eq!(seen(&system, &paragraph), shown);
        system.mirror(&mut paragraph, true);
        assert_eq!(seen(&system, &paragraph), mirrored);
        system.mirror(&mut paragraph, false);
        assert_eq!(seen(&system, &paragraph), shown);
    }
}

#[test]
fn what_sets_a_name_apart_is_not_seen() {
    let mut system = with_every_font();
    for (text, apart) in [("Ana", "\u{2068}Ana\u{2069}"), ("דן", "\u{2068}דן\u{2069}")] {
        let mut scene = Scene::new();
        let plain = glyphs(&mut system, &mut scene, text);
        let set_apart = glyphs(&mut system, &mut scene, apart);
        assert_eq!(set_apart, plain, "{text}");
        let widths = [text, apart].map(|text| system.measure(text, STYLE, None));
        assert_eq!(widths[0], widths[1], "{text}");
    }
}

#[test]
fn brackets_stay_with_what_they_hold_whichever_way_it_runs() {
    let mut system = with_every_font();
    for text in ["(שלום)", "abcשלום", "שלום,"] {
        let mut paragraph = system.paragraph(text, STYLE);
        let (width, height) = paragraph.extent();
        assert_eq!(paragraph.min_width(), width, "{text} is one word");
        system.set_width(&mut paragraph, Some(width));
        assert_eq!(paragraph.extent().1, height);
    }
}

#[test]
fn every_caret_of_a_text_that_runs_both_ways_is_found_again() {
    let mut system = with_every_font();
    let words = [
        "crab", "שלום", "عربي", "12", "(", ")", " ", " ", "\n", "漢字", "a-ב", "\t",
    ];
    let mut seed = 3_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    for round in 0..400 {
        let parts = (0..=next(12)).map(|_| words[next(words.len())]);
        let text = parts.collect::<Vec<_>>().join([" ", ""][next(2)]);
        let style = TextStyle {
            align: [Align::Start, Align::Center, Align::End][next(3)],
            justifies: next(2) == 1,
            ..STYLE
        };
        let mut paragraph = system.paragraph(&text, style);
        system.mirror(&mut paragraph, next(2) == 1);
        system.set_width(&mut paragraph, Some(60.0 + next(140) as f32));

        let bounds = text.grapheme_indices(true).map(|(at, _)| at);
        for byte in bounds.chain([text.len()]) {
            for upstream in [false, true] {
                let [x, top, height] = system.caret(&paragraph, Position { byte, upstream });
                let found = system.position_at(&paragraph, x, top + height / 2.0);
                let again = system.caret(&paragraph, found);
                assert!(
                    again[1] == top && (again[0] - x).abs() < 0.02,
                    "round {round}: {text:?}, {byte} at {x} is found at {found:?}, {}",
                    again[0]
                );
            }
        }
    }
}

#[test]
fn a_highlight_of_text_that_runs_both_ways_covers_each_part_of_it() {
    let mut system = with_every_font();
    let text = "abc שלום xyz";
    let paragraph = system.paragraph(text, STYLE);
    let taken = |range: Range<usize>| {
        let mut rects = Vec::new();
        system.highlight(&paragraph, range, |rect| rects.push(rect));
        rects
    };
    let letters = letters(&system, &paragraph);
    let width = |range: Range<usize>| -> f32 {
        letters[range].iter().map(|(_, [from, to])| to - from).sum()
    };
    let whole = taken(0..text.len());
    assert_eq!(whole.len(), 1, "{whole:?}");
    assert!((whole[0].w - paragraph.extent().0).abs() < 0.05);

    let apart = taken(2..6);
    assert_eq!(
        apart.len(),
        2,
        "the end of one part and the start of the other"
    );
    let taken: f32 = apart.iter().map(|rect| rect.w).sum();
    assert!((taken - width(2..5)).abs() < 0.05);
}

#[test]
fn an_ellipsis_ends_a_line_where_its_text_does() {
    let mut system = with_every_font();
    let style = TextStyle {
        max_lines: Some(1),
        ..STYLE
    };
    for (text, ends_left) in [("one two three four", false), ("אחת שתיים שלוש ארבע", true)]
    {
        let mut paragraph = system.paragraph(text, style);
        system.set_width(&mut paragraph, Some(70.0));
        assert!(paragraph.lines.ellipsized());
        let mut scene = Scene::new();
        let drawn = emitted(&mut system, &paragraph, &mut scene);
        let at = |rect: &Rect| rect.x + rect.w / 2.0;
        let middle = drawn.iter().map(|(rect, _)| at(rect)).sum::<f32>() / drawn.len() as f32;
        let mut flat = drawn.iter().filter(|(rect, _)| rect.w > 3.0 * rect.h);
        let (dots, _) = flat.next().expect("the dots");
        assert_eq!(at(dots) < middle, ends_left, "{text}");
    }
}

#[test]
fn a_tab_goes_to_the_next_stop() {
    let mut system = TextSystem::new();
    let stop = 8.0 * system.measure(" ", STYLE, None).0;
    let mut after = |text: &str| {
        let paragraph = system.paragraph(text, STYLE);
        let byte = text.rfind('\t').expect("a tab") + 1;
        system.caret(&paragraph, byte.into())[0]
    };
    assert!((after("\tb") - stop).abs() < 0.01);
    assert!((after("a\tb") - stop).abs() < 0.01);
    assert!((after("a\t\tb") - 2.0 * stop).abs() < 0.01);
    assert!((after("wide enough\tb") / stop).fract() < 0.01);
}

#[test]
fn a_word_is_shaped_for_the_way_it_runs() {
    let mut system = with_every_font();
    system.paragraph("(a", STYLE);
    let known = system.typesetter.get_mut().words.len();
    system.paragraph("שלום (", STYLE);
    let alone = system.paragraph("(", STYLE);
    let turned = system.paragraph("ש(", STYLE);
    assert!(system.typesetter.get_mut().words.len() > known);
    assert!(alone.extent().0 > 0.0 && turned.extent().0 > alone.extent().0);
}
