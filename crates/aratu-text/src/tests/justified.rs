use super::{STYLE, with_every_font};
use crate::{Align, Paragraph, Position, TextStyle, TextSystem};

const JUSTIFIED: TextStyle = TextStyle {
    justifies: true,
    ..STYLE
};
const TIDE: &str = "The crab scuttles sideways across the mangrove roots at low tide, and hides \
                    under a stone before the water comes back.";

fn in_width(system: &mut TextSystem, text: &str, style: TextStyle, width: f32) -> Paragraph {
    let mut paragraph = system.paragraph(text, style);
    system.set_width(&mut paragraph, Some(width));
    paragraph
}

// The ends of what is written in each row, without the blanks after it.
fn ends(system: &TextSystem, paragraph: &Paragraph) -> Vec<[f32; 2]> {
    let text = paragraph.text();
    let starts: Vec<usize> = paragraph.lines.row_starts().collect();
    let ends = starts[1..].iter().copied().chain([text.len()]);
    let rows = starts.iter().zip(ends);
    rows.map(|(start, end)| {
        let end = start + text[*start..end].trim_end().len();
        let last = Position {
            byte: end,
            upstream: true,
        };
        let places = [Position::from(*start), last];
        let [one, other] = places.map(|at| system.caret(paragraph, at)[0]);
        [one.min(other), one.max(other)]
    })
    .collect()
}

fn is_near(one: f32, other: f32) -> bool {
    (one - other).abs() < 0.02
}

#[test]
fn the_rows_of_a_justified_text_reach_both_sides_but_the_last() {
    let mut system = TextSystem::new();
    let plain = in_width(&mut system, TIDE, STYLE, 180.0);
    for align in [Align::Start, Align::Center, Align::End] {
        let style = TextStyle { align, ..JUSTIFIED };
        let paragraph = in_width(&mut system, TIDE, style, 180.0);
        let rows = ends(&system, &paragraph);
        assert_eq!(rows.len(), plain.rows());
        let (last, stretched) = rows.split_last().expect("rows");
        for [left, right] in stretched {
            assert!(is_near(*left, 0.0) && is_near(*right, 180.0), "{rows:?}");
        }
        let own = in_width(&mut system, TIDE, TextStyle { align, ..STYLE }, 180.0);
        let [left, right] = *ends(&system, &own).last().expect("a last row");
        assert!(is_near(last[0], left) && is_near(last[1], right));
    }
}

#[test]
fn a_line_that_ends_by_itself_keeps_its_spaces() {
    let mut system = TextSystem::new();
    let text = "at low tide\nthe crab scuttles sideways across the roots\n\nand back again";
    let paragraph = in_width(&mut system, text, JUSTIFIED, 200.0);
    let plain = in_width(&mut system, text, STYLE, 200.0);
    let [rows, natural] = [&paragraph, &plain].map(|paragraph| ends(&system, paragraph));
    let stretched = rows.iter().zip(&natural).map(|(one, other)| one != other);
    let stretched: Vec<bool> = stretched.collect();
    assert_eq!(stretched, [false, true, false, false, false], "{rows:?}");
}

#[test]
fn a_justified_text_that_wraps_takes_all_the_width_it_has() {
    let mut system = TextSystem::new();
    let paragraph = in_width(&mut system, TIDE, JUSTIFIED, 180.0);
    assert_eq!(paragraph.extent().0, 180.0);
    assert_eq!(system.measure(TIDE, JUSTIFIED, Some(180.0)).0, 180.0);
    let short = in_width(&mut system, "low tide", JUSTIFIED, 180.0);
    assert_eq!(short.extent(), system.measure("low tide", STYLE, None));
    assert_eq!(paragraph.alignment_width(), Some(180.0));
}

#[test]
fn a_row_with_an_ellipsis_keeps_its_spaces_and_one_with_none_does_not() {
    let mut system = TextSystem::new();
    for has_ellipsis in [true, false] {
        let style = TextStyle {
            max_lines: Some(2),
            has_ellipsis,
            ..JUSTIFIED
        };
        let paragraph = in_width(&mut system, TIDE, style, 180.0);
        assert_eq!(paragraph.lines.ellipsized(), has_ellipsis);
        let last = paragraph.lines.row_starts().last().expect("two rows");
        let kept = paragraph.lines.row_lengths().last().expect("two rows");
        let kept = TIDE[last..last + kept].trim_end().len();
        let end = system.caret(&paragraph, (last + kept).into())[0];
        assert_eq!(is_near(end, 180.0), !has_ellipsis, "{end}");
    }
}

#[test]
fn ideographs_move_apart_as_they_have_no_spaces() {
    let mut system = with_every_font();
    let text = "螃蟹在退潮时横穿红树林的根部,然后在潮水回来之前躲在石头下面。";
    let paragraph = in_width(&mut system, text, JUSTIFIED, 150.0);
    let rows = ends(&system, &paragraph);
    let (_, stretched) = rows.split_last().expect("rows");
    assert!(stretched.len() > 1);
    for [left, right] in stretched {
        assert!(is_near(*left, 0.0) && is_near(*right, 150.0), "{rows:?}");
    }
    let middle = system.caret(&paragraph, "螃蟹在".len().into())[0];
    let natural = system.measure("螃蟹在", STYLE, None).0;
    assert!(middle > natural, "{middle} of {natural}");
}

#[test]
fn a_word_alone_in_its_row_stays_where_the_text_is_aligned() {
    let mut system = TextSystem::new();
    let text = "incomprehensibilities at low tide";
    let style = TextStyle {
        align: Align::End,
        ..JUSTIFIED
    };
    let word = system.measure("incomprehensibilities", STYLE, None).0;
    let paragraph = in_width(&mut system, text, style, word + 10.0);
    assert!(is_near(ends(&system, &paragraph)[0][0], 10.0));
}
