use aratu_scene::{Rgba, Scene};

use super::{AS_TEXT_VIEW, STYLE, inks, with_every_font};
use crate::{Change, Paragraph, TextStyle, TextSystem};

#[test]
fn a_long_text_edited_is_laid_out_as_if_it_had_been_written_so() {
    let words = [
        "crab", "mangrove", "é", "漢字", "->", " ", "\n", "\n\n", "🦀", "שלום", "(12)", "\r\n",
    ];
    let mut system = with_every_font();
    let mut seed = 11_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    let mut in_place = 0;
    for round in 0..60 {
        let words = &words[..words.len() - usize::from(round % 10 != 9)];
        let parts = (0..400).map(|_| words[next(9 + 2 * (round % 3 / 2))]);
        let mut text = parts.collect::<Vec<_>>().join([" ", ""][round % 2]);
        let style = [STYLE, AS_TEXT_VIEW][round / 2 % 2];
        let mut edited = system.paragraph(&text, style);
        system.set_width(&mut edited, Some(60.0 + next(400) as f32));
        for step in 0..20 {
            let bounds: Vec<usize> = text.char_indices().map(|(at, _)| at).collect();
            let at = bounds[next(bounds.len())];
            let most = [0, 3, 40, 400][next(4)];
            let to = at + next(1 + most);
            let to = text.ceil_char_boundary(to.min(text.len()));
            let typed = (0..next(4)).map(|_| words[next(words.len())]);
            let mut new = text.clone();
            new.replace_range(at..to, &typed.collect::<String>());

            edited.take_change();
            system.set_text(&mut edited, &new);
            in_place += usize::from(edited.take_change() != Change::All);
            let mut written = system.paragraph(&new, style);
            system.set_width(&mut written, edited.width);
            written.take_change();
            let width = Some(60.0 + next(400) as f32);
            let sizes = [&mut edited, &mut written].map(|text| system.size_at(text, width));
            assert_eq!(sizes[0], sizes[1], "round {round}, step {step}");
            let same = edited.lines.unmeasured() == written.lines.unmeasured();
            assert!(same, "round {round}, step {step}");
            text = new;
        }
    }
    assert!(
        in_place > 400,
        "{in_place} of 1,200 with as many rows as before"
    );
}

#[test]
fn an_edit_tells_which_rows_are_others() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let lines = [
        "The crabs climb the roots when the tide comes in.",
        "",
        "Mud.",
    ];
    let mut text = lines.repeat(20).join("\n");
    let mut paragraph = system.paragraph(&text, STYLE);
    system.set_width(&mut paragraph, Some(150.0));
    let mut rows_of = |system: &mut TextSystem, paragraph: &Paragraph| {
        let mut out = Vec::new();
        system.emit(paragraph, 0..paragraph.rows(), 2.0, &mut scene, &mut out);
        let row = |row: usize| {
            let of_row = out.iter().filter(move |glyph| glyph.row as usize == row);
            of_row.copied().collect::<Vec<_>>()
        };
        (0..paragraph.rows()).map(row).collect::<Vec<_>>()
    };
    assert_eq!(paragraph.take_change(), Change::All);
    let mut before = rows_of(&mut system, &paragraph);

    let mut seed = 9_u32;
    let mut next = |below: usize| {
        seed = seed.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (seed >> 16) as usize % below
    };
    let mut counts = [0, 0, 0];
    for step in 0..600 {
        let edits = 1 + step % 3 / 2;
        for _ in 0..edits {
            let at = next(text.len());
            let to = (at + next(3)).min(text.len());
            let mut new = text.clone();
            new.replace_range(at..to, ["", "i", "l", "w", "crab", " "][next(6)]);
            system.set_text(&mut paragraph, &new);
            text = new;
        }
        let now = rows_of(&mut system, &paragraph);
        match paragraph.take_change() {
            Change::None => {
                assert_eq!(before, now, "step {step}");
                counts[0] += 1;
            }
            Change::Rows(rows) => {
                let others = |(at, pair): (usize, (_, _))| (pair.0 != pair.1).then_some(at);
                let others = before.iter().zip(&now).enumerate().filter_map(others);
                let others: Vec<usize> = others.collect();
                let span = match (others.first(), others.last()) {
                    (Some(first), Some(last)) => last + 1 - first,
                    _ => 0,
                };
                let within = others.iter().all(|row| rows.contains(row));
                let near = rows.len() <= span + 1 || edits > 1;
                assert_eq!(before.len(), now.len());
                assert!(within && near, "step {step}: {rows:?}, {others:?}");
                counts[1] += 1;
            }
            Change::All => counts[2] += 1,
        }
        before = now;
    }
    assert!(counts.iter().all(|times| *times > 20), "{counts:?}");
}

#[test]
fn a_script_first_typed_in_a_long_text_finds_its_font() {
    let mut system = with_every_font();
    let text = "crab ".repeat(200);
    let typed = text.clone() + "漢字";
    let mut edited = system.paragraph(&text, STYLE);
    system.set_text(&mut edited, &typed);
    let written = system.paragraph(&typed, STYLE);
    assert_eq!(edited.extent(), written.extent());
}

#[test]
fn a_word_is_shaped_once_for_every_size() {
    let mut system = TextSystem::new();
    system.paragraph("crab crab", STYLE);
    let known = system.typesetter.get_mut().words.len();

    system.paragraph("crab", TextStyle::new(12.0, Rgba::BLACK));

    assert_eq!(known, 2, "the word and the space");
    assert_eq!(
        system.typesetter.get_mut().words.len(),
        known,
        "no new entry"
    );
}

#[test]
fn the_word_cache_keeps_two_generations_at_most() {
    let mut system = TextSystem::new();
    for word in 0..5_000 {
        system.paragraph(format!("w{word}"), STYLE);
    }
    assert!(
        system.typesetter.get_mut().words.len() <= 2 * 2048,
        "{} words",
        system.typesetter.get_mut().words.len()
    );
    assert!(
        system.typesetter.get_mut().words.len() > 2048,
        "the younger generation is full"
    );
}

#[test]
fn punctuation_marks_stay_in_one_word() {
    let mut system = TextSystem::new();
    let arrow = system.paragraph("a->b", STYLE);
    let (width, height) = arrow.extent();
    let mut narrow = system.paragraph("a->b", STYLE);

    system.set_width(&mut narrow, Some(width * 0.6));

    assert!(narrow.extent().1 > height, "wrapped");
    let lines = &narrow.lines;
    assert!(
        lines.row_lengths().all(|glyphs| glyphs != 1),
        "no line holds `-` or `>` alone"
    );
}

#[test]
fn a_reset_paragraph_has_the_metrics_of_a_new_one() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("small\nold label", STYLE);
    system.set_width(&mut paragraph, Some(12.0));
    let style = TextStyle::new(24.0, Rgba::rgb(255, 0, 0));
    system.reset(&mut paragraph, "New label", style);
    let mut fresh = system.paragraph("New label", style);
    assert_eq!(paragraph.color(), style.color);
    assert_eq!(paragraph.extent(), fresh.extent());
    system.set_width(&mut paragraph, Some(12.0));
    system.set_width(&mut fresh, Some(12.0));
    assert_eq!(paragraph.extent(), fresh.extent());
}

#[test]
fn an_empty_replacement_has_no_old_glyphs() {
    let mut system = TextSystem::new();
    let mut paragraph = system.paragraph("old", STYLE);
    system.reset(&mut paragraph, "", STYLE);
    assert_eq!(inks(&mut system, &paragraph, &mut Scene::new()), []);
    assert_eq!(paragraph.extent(), system.paragraph("", STYLE).extent());
}

#[test]
fn a_paragraph_is_measured_and_rewritten_without_starting_over() {
    let mut system = TextSystem::new();
    let mut scene = Scene::new();
    let mut paragraph = system.paragraph("12", STYLE);
    let (two_digits, _) = paragraph.extent();

    system.set_text(&mut paragraph, "123");
    let (three_digits, height) = paragraph.extent();
    let inks = inks(&mut system, &paragraph, &mut scene);

    assert!(three_digits > two_digits);
    assert_eq!(height, 20.0);
    assert_eq!(inks.len(), 3);
}
