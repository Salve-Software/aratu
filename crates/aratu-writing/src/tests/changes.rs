use std::ops::Range;

use super::{Random, runs};
use crate::line::LineKind;
use crate::mark::{Mark, Style};
use crate::text::RichText;

#[derive(Clone, Debug, PartialEq)]
struct Letters {
    kind: LineKind,
    level: u8,
    letters: Vec<(char, Style)>,
}

// The same text, by single letters.
fn letters_of(text: &RichText) -> Vec<Letters> {
    let lines = runs(text).into_iter().map(|(kind, level, runs)| Letters {
        kind,
        level,
        letters: runs
            .into_iter()
            .flat_map(|(run, style)| {
                let letters: Vec<char> = run.chars().collect();
                letters
                    .into_iter()
                    .map(move |letter| (letter, style.clone()))
            })
            .collect(),
    });
    lines.collect()
}

fn place(lines: &[Letters], at: usize) -> (usize, usize) {
    let mut start = 0;
    for (index, line) in lines.iter().enumerate() {
        let length: usize = line
            .letters
            .iter()
            .map(|(letter, _)| letter.len_utf8())
            .sum();
        if at <= start + length {
            let mut byte = start;
            let before = line.letters.iter().take_while(|(letter, _)| {
                byte += letter.len_utf8();
                byte <= at
            });
            return (index, before.count());
        }
        start += length + 1;
    }
    (
        lines.len() - 1,
        lines.last().map_or(0, |line| line.letters.len()),
    )
}

fn some_range(random: &mut Random, text: &RichText) -> Range<usize> {
    let plain = text.plain();
    let ends = [0, 1].map(|_| {
        let at = random.below(plain.len() + 1);
        plain.floor_char_boundary(at)
    });
    ends[0].min(ends[1])..ends[0].max(ends[1])
}

#[test]
fn styles_are_changed_as_letter_by_letter() {
    let mut random = Random(0xca11);
    for round in 0..20_000 {
        let mut text = random.text(5);
        let mut simple = letters_of(&text);
        let range = text.whole(some_range(&mut random, &text));
        let [from, to] = [range.start, range.end].map(|at| place(&simple, at));
        let (mark, is_on) = (random.mark(), random.below(2) == 0);
        for (index, line) in simple.iter_mut().enumerate() {
            for (at, (_, style)) in line.letters.iter_mut().enumerate() {
                if (index, at) >= from && (index, at) < to && line.kind != LineKind::Code {
                    style.set(&mark, is_on);
                }
            }
        }
        if is_on {
            text.mark(range.clone(), &mark);
        } else {
            text.unmark(range.clone(), &mark);
        }
        assert_eq!(
            letters_of(&text),
            simple,
            "round {round}, {range:?} {mark:?} {is_on}"
        );
        let has_letters = |line: &Letters| !line.letters.is_empty();
        let is_marked = is_on && from != to && simple[from.0..=to.0].iter().any(has_letters);
        let is_code = simple[from.0..=to.0]
            .iter()
            .any(|line| line.kind == LineKind::Code);
        if is_marked && !is_code && from.0 == to.0 {
            assert!(text.is_marked(range, &mark), "round {round}");
        }
    }
}

#[test]
fn a_part_is_replaced_as_letter_by_letter() {
    let mut random = Random(0x9e37);
    for round in 0..20_000 {
        let (mut text, by) = (random.text(5), random.text(3));
        let range = text.whole(some_range(&mut random, &text));
        let plain = {
            let mut plain = text.plain();
            plain.replace_range(range.clone(), &by.plain());
            plain
        };
        let [simple, new] = [&text, &by].map(letters_of);
        let [from, to] = [range.start, range.end].map(|at| place(&simple, at));
        let mut wanted: Vec<Vec<(char, Style)>> = simple[..from.0]
            .iter()
            .map(|line| line.letters.clone())
            .collect();
        let mut open = simple[from.0].letters[..from.1].to_vec();
        for (at, line) in new.iter().enumerate() {
            if at > 0 {
                wanted.push(std::mem::take(&mut open));
            }
            open.extend(line.letters.iter().cloned());
        }
        open.extend(simple[to.0].letters[to.1..].iter().cloned());
        wanted.push(open);
        wanted.extend(simple[to.0 + 1..].iter().map(|line| line.letters.clone()));
        text.replace(range.clone(), by);
        assert_eq!(text.plain(), plain, "round {round}, {range:?}");
        assert_eq!(text.len(), plain.len());
        let changed = letters_of(&text);
        assert_eq!(changed.len(), wanted.len(), "round {round}");
        for (line, mut wanted) in changed.into_iter().zip(wanted) {
            if line.kind == LineKind::Code {
                for (_, style) in &mut wanted {
                    *style = Style::default();
                }
            }
            assert_eq!(line.letters, wanted, "round {round}, {range:?}");
        }
    }
}

#[test]
fn what_is_taken_out_and_put_back_is_as_it_was() {
    let mut random = Random(0x1dea);
    for round in 0..20_000 {
        let text = random.text(5);
        let range = text.whole(some_range(&mut random, &text));
        let part = text.slice(range.clone());
        assert_eq!(part.plain(), text.plain()[range.clone()], "round {round}");
        let mut again = text.clone();
        again.replace(range.clone(), part);
        assert_eq!(again.plain(), text.plain(), "round {round}");
    }
}

#[test]
fn a_line_without_letters_becomes_what_is_joined_to_it() {
    let mut text = RichText::from("\nTitle\nwords\n");
    text.set_kind(1..1, LineKind::Heading(1));
    text.replace(0..1, "");
    assert_eq!(
        (text.plain().as_str(), text.kind_at(0)),
        ("Title\nwords\n", LineKind::Heading(1))
    );
    text.replace(5..6, "");
    assert_eq!(
        (text.plain().as_str(), text.kind_at(8)),
        ("Titlewords\n", LineKind::Heading(1))
    );
    let title = text.slice(0..10);
    text.replace(11..11, title);
    assert_eq!(
        text.kind_at(11),
        LineKind::Heading(1),
        "a whole line that was copied"
    );
    let word = text.slice(0..5);
    let mut other = RichText::new();
    other.replace(0..0, word);
    assert_eq!(other.kind_at(0), LineKind::Plain, "only a word of it");
}

#[test]
fn a_name_is_taken_whole() {
    let mut text = RichText::from("Ask  now");
    text.replace(4..4, RichText::styled("@Ana", &Style::standing_for("7")));
    assert_eq!(text.plain(), "Ask @Ana now");
    assert_eq!(text.slice(6..7).plain(), "@Ana");
    text.replace(7..8, "");
    assert_eq!(text.plain(), "Ask  now");
    text.mark(0..3, &Mark::Bold);
    assert!(text.is_marked(0..3, &Mark::Bold) && !text.is_marked(0..4, &Mark::Bold));
}
