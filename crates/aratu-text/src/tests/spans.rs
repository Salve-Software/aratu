use aratu_scene::{Rect, Rgba, Scene};

use super::with_every_font;
use crate::{EmittedGlyph, Icon, Ink, Paragraph, Span, TextStyle, TextSystem, Weight};

const RED: Rgba = Rgba::rgb(255, 0, 0);
const BLUE: Rgba = Rgba::rgb(0, 0, 255);

fn style() -> TextStyle {
    TextStyle::new(16.0, Rgba::BLACK)
}

fn set(system: &mut TextSystem, parts: &[(&str, Span)]) -> Paragraph {
    let (mut text, mut spans) = (String::new(), Vec::new());
    for (part, span) in parts {
        text.push_str(part);
        spans.push((text.len(), *span));
    }
    let mut paragraph = Paragraph::new(style());
    system.set_spans(&mut paragraph, text, spans, style());
    paragraph
}

fn emitted(system: &mut TextSystem, paragraph: &Paragraph, scale: f32) -> Vec<EmittedGlyph> {
    let (mut scene, mut out) = (Scene::new(), Vec::new());
    system.emit(paragraph, 0..paragraph.rows(), scale, &mut scene, &mut out);
    out
}

fn look(glyph: &EmittedGlyph) -> (Rect, Rgba) {
    match glyph.ink {
        Ink::Mask(style) => (glyph.rect, style.color),
        Ink::Color(_) => (glyph.rect, Rgba::TRANSPARENT),
    }
}

fn bold() -> Span {
    Span {
        weight: Some(Weight::BOLD),
        ..Span::default()
    }
}

fn in_color(color: Rgba) -> Span {
    Span {
        color: Some(color),
        ..Span::default()
    }
}

#[test]
fn each_part_is_as_wide_as_it_would_be_alone() {
    let mut system = with_every_font();
    let paragraph = set(
        &mut system,
        &[("Low tide ", Span::default()), ("on Saturday", bold())],
    );
    let regular = system.measure("Low tide ", style(), None).0;
    let weight = Weight::BOLD;
    let heavy = system
        .measure("on Saturday", TextStyle { weight, ..style() }, None)
        .0;
    let light = system.measure("on Saturday", style(), None).0;
    assert!((paragraph.extent().0 - regular - heavy).abs() < 0.01);
    assert!(heavy > light);
}

#[test]
fn a_row_does_not_break_where_a_part_ends_inside_a_word() {
    let mut system = with_every_font();
    let parts = [
        ("a man", Span::default()),
        ("gro", bold()),
        ("ve", in_color(RED)),
    ];
    let mut paragraph = set(&mut system, &parts);
    let whole = paragraph.extent().0;
    system.set_width(&mut paragraph, Some(whole - 4.0));
    assert_eq!(paragraph.rows(), 2);
    let [x, y, _] = system.caret(&paragraph, 2.into());
    let second = paragraph.line_height();
    assert_eq!(
        (x, y),
        (0.0, second),
        "all of the word is in the second row"
    );
}

#[test]
fn letters_are_in_the_color_of_their_part() {
    let mut system = with_every_font();
    let paragraph = set(
        &mut system,
        &[
            ("ab ", in_color(RED)),
            ("cd", Span::default()),
            ("ef", in_color(BLUE)),
        ],
    );
    let colors: Vec<_> = emitted(&mut system, &paragraph, 2.0)
        .iter()
        .map(|one| look(one).1)
        .collect();
    let black = Rgba::BLACK;
    assert_eq!(colors, [RED, RED, black, black, BLUE, BLUE]);

    let hebrew = set(
        &mut system,
        &[("שלום ", in_color(RED)), ("עולם", in_color(BLUE))],
    );
    let mut glyphs: Vec<_> = emitted(&mut system, &hebrew, 2.0)
        .iter()
        .map(look)
        .collect();
    glyphs.sort_by(|(one, _), (other, _)| one.x.total_cmp(&other.x));
    let colors: Vec<_> = glyphs.into_iter().map(|(_, color)| color).collect();
    assert_eq!(
        colors,
        [[BLUE; 4], [RED; 4]].concat(),
        "it runs from the right"
    );
}

#[test]
fn letters_of_two_colors_still_join() {
    let mut system = with_every_font();
    let whole = set(&mut system, &[("سلام", in_color(RED))]);
    let apart = set(
        &mut system,
        &[("سل", in_color(RED)), ("ام", in_color(BLUE))],
    );
    let (whole, apart) = (
        emitted(&mut system, &whole, 2.0),
        emitted(&mut system, &apart, 2.0),
    );
    let rects = |glyphs: &[EmittedGlyph]| glyphs.iter().map(|one| one.rect).collect::<Vec<_>>();
    assert_eq!(rects(&whole), rects(&apart));
    assert!(apart.iter().any(|one| look(one).1 == BLUE));
}

#[test]
fn a_line_goes_under_a_part_in_each_of_its_rows_and_one_through_another() {
    let under = Span {
        underline: true,
        color: Some(BLUE),
        ..Span::default()
    };
    let through = Span {
        strike: true,
        ..Span::default()
    };
    let mut system = with_every_font();
    let parts = [
        ("See ", Span::default()),
        ("the chart of tides", under),
        (" ", Span::default()),
        ("gone", through),
    ];
    let mut paragraph = set(&mut system, &parts);
    system.set_width(&mut paragraph, Some(100.0));
    let glyphs = emitted(&mut system, &paragraph, 2.0);
    let rows = glyphs.iter().map(|glyph| glyph.row);
    assert!(rows.is_sorted(), "one row after the other");
    let looks = glyphs.iter().map(|glyph| (glyph.row, look(glyph)));
    let bars: Vec<_> = looks.filter(|(_, (rect, _))| rect.h < 3.0).collect();
    let of_row = |row: u32| {
        bars.iter()
            .filter(move |(at, (_, color))| (*at, *color) == (row, BLUE))
    };

    let start = system.caret(&paragraph, 4.into())[0];
    let from = of_row(0)
        .map(|(_, (rect, _))| rect.x)
        .fold(f32::MAX, f32::min);
    assert!((from - start).abs() <= 0.5, "{from} and {start}");
    assert!(of_row(0).count() >= 2, "more than one piece is long");
    assert!(of_row(1).count() >= 1);
    for (row, (rect, _)) in bars.iter().filter(|(_, (_, color))| *color == BLUE) {
        let foot = (*row as f32 + 1.0) * 20.0;
        assert!(
            (foot - 6.0..foot).contains(&rect.y) && rect.h >= 0.5,
            "{rect:?}"
        );
    }
    let mut ends = of_row(0)
        .map(|(_, (rect, _))| [rect.x, rect.x + rect.w])
        .collect::<Vec<_>>();
    ends.sort_by(|one, other| one[0].total_cmp(&other[0]));
    assert!(
        ends.windows(2).all(|pair| pair[0][1] == pair[1][0]),
        "with no gap: {ends:?}"
    );

    let through = bars.iter().filter(|(_, (_, color))| *color == Rgba::BLACK);
    let (_, (strike, _)) = through.clone().next().expect("the other line");
    let [x, y, _] = system.caret(&paragraph, (paragraph.text().len() - 4).into());
    assert!((strike.x - x).abs() <= 0.5, "{strike:?} from {x}");
    assert!((y + 7.0..y + 14.0).contains(&strike.y), "{strike:?} in {y}");
}

#[test]
fn an_icon_takes_the_room_of_an_em_among_letters() {
    const SQUARE: Icon = Icon::new("<svg viewBox='0 0 1 1'><path d='M0 0h1v1H0z'/></svg>");
    let icon = Span {
        icon: Some(SQUARE),
        color: Some(RED),
        ..Span::default()
    };
    let mut system = with_every_font();
    let parts = [
        ("a ", Span::default()),
        ("\u{fffc}", icon),
        (" b", Span::default()),
    ];
    let paragraph = set(&mut system, &parts);
    let before = system.measure("a ", style(), None).0;
    let glyphs = emitted(&mut system, &paragraph, 2.0);
    let (rect, color) = look(&glyphs[1]);
    assert_eq!((rect.w, rect.h, color), (16.0, 16.0, RED));
    assert!((rect.x - before).abs() <= 0.5);
    let after = system.caret(&paragraph, 5.into())[0];
    assert!(
        (after - before - 16.0).abs() < 0.01,
        "{after} after {before}"
    );
}

#[test]
fn a_part_in_another_script_finds_its_fonts() {
    let mut system = with_every_font();
    let paragraph = set(&mut system, &[("Tide ", Span::default()), ("潮", bold())]);
    let heavy = TextStyle {
        weight: Weight::BOLD,
        ..style()
    };
    let alone = system.measure("潮", heavy, None).0;
    let before = system.measure("Tide ", style(), None).0;
    assert!(alone > 10.0 && (paragraph.extent().0 - before - alone).abs() < 0.01);
}

#[test]
fn parts_stay_apart_in_another_style_and_go_with_another_text() {
    let mut system = with_every_font();
    let mut paragraph = set(
        &mut system,
        &[("ab", in_color(RED)), ("cd", Span::default())],
    );
    let larger = TextStyle::new(32.0, BLUE);
    system.restyle(&mut paragraph, larger);
    assert!(paragraph.has_spans());
    let colors: Vec<_> = emitted(&mut system, &paragraph, 1.0)
        .iter()
        .map(|one| look(one).1)
        .collect();
    assert_eq!(colors, [RED, RED, BLUE, BLUE]);

    system.set_text(&mut paragraph, "ef");
    assert!(!paragraph.has_spans());
    let colors: Vec<_> = emitted(&mut system, &paragraph, 1.0)
        .iter()
        .map(|one| look(one).1)
        .collect();
    assert_eq!(colors, [BLUE, BLUE]);
}

#[test]
fn a_long_text_in_parts_is_forgotten_with_its_fonts() {
    let mut system = with_every_font();
    let line = "The crabs climb the roots when the tide comes in.\n".repeat(20);
    let mut paragraph = set(&mut system, &[(&line, bold())]);

    let text = line + "Mud.";
    system.set_text(&mut paragraph, &text);

    assert_eq!(paragraph.extent(), system.measure(&text, style(), None));
}

#[test]
fn a_text_cut_short_ends_in_the_color_of_what_is_left_out() {
    let mut system = with_every_font();
    let style = TextStyle {
        max_lines: Some(1),
        ..style()
    };
    let mut paragraph = Paragraph::new(style);
    let spans = vec![(3, Span::default()), (40, in_color(RED))];
    let text = "ab cd ef gh ij kl mn op qr st uv wx yz";
    system.set_spans(&mut paragraph, text, spans, style);
    system.set_width(&mut paragraph, Some(80.0));
    let glyphs = emitted(&mut system, &paragraph, 1.0);
    assert!(glyphs.len() < 20);
    assert_eq!(glyphs.last().map(|last| look(last).1), Some(RED));
}

#[test]
fn a_text_in_parts_of_one_style_is_laid_out_as_a_text_of_none() {
    let words = [
        "crab ",
        "mangrove",
        "é ",
        "漢字",
        " (12) ",
        "\n",
        "🦀",
        "שלום ",
        "\t",
        "a-b",
        "مد",
    ];
    let mut seed = 3_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    let mut system = with_every_font();
    for round in 0..300 {
        let parts: Vec<_> = (0..=next(7)).map(|_| words[next(words.len())]).collect();
        let text = parts.concat();
        let mut spans = Vec::new();
        let mut end = 0;
        for part in &parts {
            end += part.len();
            let color = if next(2) == 0 { RED } else { BLUE };
            spans.push((end, in_color(color)));
        }
        let ends: Vec<_> = spans.clone();
        let mut apart = Paragraph::new(style());
        system.set_spans(&mut apart, &text, spans, style());
        let mut plain = system.paragraph(&text, style());
        let width = Some(20.0 + next(1_600) as f32 / 8.0);
        for paragraph in [&mut apart, &mut plain] {
            system.set_width(paragraph, width);
        }
        assert_eq!(
            apart.extent(),
            plain.extent(),
            "round {round}: {text:?} in {width:?}"
        );
        let (apart, plain) = (
            emitted(&mut system, &apart, 2.0),
            emitted(&mut system, &plain, 2.0),
        );
        assert_eq!(apart.len(), plain.len(), "round {round}: {text:?}");
        let both = apart.iter().zip(&plain);
        assert!(
            both.clone().all(|(one, other)| one.rect == other.rect),
            "round {round}: {text:?}"
        );
        let colors = apart.iter().map(|one| look(one).1);
        assert!(
            colors.into_iter().all(|color| color != Rgba::BLACK),
            "{ends:?}"
        );
    }
}
