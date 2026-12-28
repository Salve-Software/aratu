//! Lines with looks of their own, beside a text that is laid out as one.

use std::ops::Range;

use aratu_scene::{Rect, Rgba, Scene};

use super::{STYLE, with_every_font};
use crate::{
    Change, EmittedGlyph, LineLook, LineMark, Paragraph, Position, Span, StyledLine, TextSystem,
    Weight,
};

struct Random(u32);

impl Random {
    fn below(&mut self, end: usize) -> usize {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) as usize % end.max(1)
    }

    fn line(&mut self) -> String {
        let words = [
            "crab ",
            "mangrove ",
            "é",
            "漢字",
            " ",
            "🦀",
            "tide ",
            "in",
            "שלום ",
            "(12) ",
        ];
        let has_rtl = self.below(4) == 0;
        let count = [0, 2, 6, 14][self.below(4)];
        let words = if has_rtl { &words[..] } else { &words[..8] };
        (0..count).map(|_| words[self.below(words.len())]).collect()
    }

    fn look(&mut self) -> LineLook {
        let mark = |letters: &'static str, color| {
            Some(LineMark {
                letters: letters.into(),
                look: Span {
                    color,
                    ..Span::default()
                },
                scale: 1.0,
                takes_taps: false,
            })
        };
        let bold = Span {
            weight: Some(Weight::BOLD),
            ..Span::default()
        };
        match self.below(5) {
            0 | 1 => LineLook::default(),
            2 => LineLook {
                scale: 1.6,
                letters: bold,
                above: 0.8,
                ..LineLook::default()
            },
            _ => LineLook {
                indent: 1.5 * (1 + self.below(3)) as f32,
                above: 0.2,
                mark: mark(["\u{2022}", "12."][self.below(2)], Some(Rgba::rgb(9, 9, 9))),
                ..LineLook::default()
            },
        }
    }
}

fn plain(text: &str) -> StyledLine {
    StyledLine {
        text: text.to_owned(),
        ..StyledLine::default()
    }
}

fn of_lines(system: &mut TextSystem, lines: Vec<StyledLine>, width: Option<f32>) -> Paragraph {
    let mut paragraph = Paragraph::new(STYLE);
    system.set_lines(&mut paragraph, 0..0, lines);
    system.set_width(&mut paragraph, width);
    paragraph
}

fn emitted(system: &mut TextSystem, scene: &mut Scene, paragraph: &Paragraph) -> Vec<EmittedGlyph> {
    let mut out = Vec::new();
    system.emit(paragraph, 0..paragraph.rows(), 2.0, scene, &mut out);
    out
}

fn covered(system: &TextSystem, paragraph: &Paragraph, range: Range<usize>) -> Vec<Rect> {
    let mut covered = Vec::new();
    system.highlight(paragraph, range, |rect| covered.push(rect));
    covered
}

fn positions(text: &str) -> impl Iterator<Item = Position> + '_ {
    let bytes = text.char_indices().map(|(at, _)| at).chain([text.len()]);
    bytes.flat_map(|byte| [false, true].map(|upstream| Position { byte, upstream }))
}

#[test]
fn lines_that_are_all_alike_are_a_text_as_any() {
    let (mut system, mut scene) = (with_every_font(), Scene::new());
    let mut random = Random(5);
    for round in 0..120 {
        let lines: Vec<String> = (0..=random.below(6)).map(|_| random.line()).collect();
        let (text, width) = (lines.join("\n"), Some(60.0 + random.below(300) as f32));
        let mut whole = system.paragraph(&text, STYLE);
        system.set_width(&mut whole, width);
        let styled = lines.iter().map(|line| plain(line)).collect();
        let mut styled = of_lines(&mut system, styled, width);
        let what = format!("round {round}, {width:?}: {text:?}");
        assert_eq!(styled.text(), whole.text());
        assert_eq!(
            (styled.rows(), styled.extent()),
            (whole.rows(), whole.extent()),
            "{what}"
        );
        let shown = [&whole, &styled].map(|paragraph| emitted(&mut system, &mut scene, paragraph));
        assert_eq!(shown[0], shown[1], "{what}");
        for at in positions(&text) {
            let carets = [&whole, &styled].map(|paragraph| system.caret(paragraph, at));
            assert_eq!(carets[0], carets[1], "{at:?}, {what}");
        }
        for _ in 0..20 {
            let [x, y] = [
                random.below(360) as f32 - 20.0,
                random.below(400) as f32 - 20.0,
            ];
            let near = [&whole, &styled].map(|paragraph| system.position_at(paragraph, x, y));
            assert_eq!(near[0], near[1], "{x} {y}, {what}");
            let ends = [0, 1].map(|_| text.floor_char_boundary(random.below(text.len() + 1)));
            let range = ends[0].min(ends[1])..ends[0].max(ends[1]);
            let rects = [&whole, &styled].map(|it| {
                let covered = covered(&system, it, range.clone()).into_iter();
                let right = |rect: &Rect| (rect.x + rect.w).min(width.unwrap_or(f32::MAX));
                covered
                    .map(|rect| [rect.x, right(&rect), rect.y, rect.h])
                    .collect::<Vec<_>>()
            });
            assert_eq!(rects[0], rects[1], "{range:?}, {what}");
        }
        let sizes = [&mut whole, &mut styled].map(|paragraph| system.size_at(paragraph, None));
        assert_eq!(sizes[0], sizes[1], "{what}");
        let other = Some(40.0 + random.below(300) as f32);
        let sizes = [&mut whole, &mut styled].map(|paragraph| system.size_at(paragraph, other));
        assert_eq!(sizes[0], sizes[1], "{other:?}, {what}");
        assert_eq!(whole.min_width(), styled.min_width());
    }
}

#[test]
fn some_lines_replaced_are_as_if_all_were_new() {
    let (mut system, mut scene) = (with_every_font(), Scene::new());
    let mut random = Random(23);
    let mut in_place = 0;
    for round in 0..60 {
        let width = Some(80.0 + random.below(300) as f32);
        let line = |random: &mut Random| {
            let text = random.line();
            let half = text.floor_char_boundary(text.len() / 2);
            let bold = Span {
                weight: Some(Weight::BOLD),
                underline: true,
                ..Span::default()
            };
            StyledLine {
                spans: vec![(half, Span::default()), (text.len(), bold)],
                look: random.look(),
                text,
            }
        };
        let mut lines: Vec<StyledLine> = (0..=random.below(8)).map(|_| line(&mut random)).collect();
        let mut edited = of_lines(&mut system, lines.clone(), width);
        let mut before = emitted(&mut system, &mut scene, &edited);
        for step in 0..20 {
            edited.take_change();
            let first = random.below(lines.len());
            let is_one_letter = step % 2 == 0;
            let last = first
                + if is_one_letter {
                    1
                } else {
                    random.below(lines.len() - first + 1)
                };
            let by = if is_one_letter {
                let mut same = lines[first].clone();
                same.text.push('i');
                same.spans[1].0 += 1;
                vec![same]
            } else {
                let least = usize::from(last - first == lines.len());
                (0..least + random.below(3))
                    .map(|_| line(&mut random))
                    .collect()
            };
            lines.splice(first..last, by.clone());
            system.set_lines(&mut edited, first..last, by);
            let mut written = of_lines(&mut system, lines.clone(), edited.width);
            let what = format!("round {round}, step {step}");
            assert_eq!(edited.text(), written.text(), "{what}");
            assert_eq!(edited.extent(), written.extent(), "{what}");
            let now = emitted(&mut system, &mut scene, &edited);
            assert_eq!(now, emitted(&mut system, &mut scene, &written), "{what}");
            if let Change::Rows(rows) = edited.take_change() {
                let others = |glyphs: &[EmittedGlyph]| {
                    let others = glyphs
                        .iter()
                        .filter(|glyph| !rows.contains(&(glyph.row as usize)));
                    others.copied().collect::<Vec<_>>()
                };
                assert_eq!(others(&before), others(&now), "{what}: {rows:?}");
                in_place += 1;
            }
            let other = Some(60.0 + random.below(300) as f32);
            let sizes = [&mut edited, &mut written].map(|it| system.size_at(it, other));
            assert_eq!(sizes[0], sizes[1], "{what}");
            before = now;
        }
    }
    assert!(in_place > 300, "{in_place} of 600 letters");
}

#[test]
fn each_row_is_where_its_caret_is() {
    let mut system = with_every_font();
    let mut random = Random(71);
    for _ in 0..80 {
        let count = 1 + random.below(9);
        let lines = (0..count).map(|_| StyledLine {
            look: random.look(),
            ..plain(&random.line())
        });
        let lines = lines.collect();
        let paragraph = of_lines(&mut system, lines, Some(120.0 + random.below(200) as f32));
        let places: Vec<[f32; 2]> = (0..paragraph.rows())
            .map(|row| {
                let [_, top, height] = system.caret(&paragraph, paragraph.start_of_row(row).into());
                [top, top + height]
            })
            .collect();
        let (_, bottom) = paragraph.extent();
        assert!((places.last().expect("a row")[1] - bottom).abs() < 0.01);
        for _ in 0..20 {
            let from = random.below(bottom as usize + 40) as f32 - 20.0;
            let to = from + random.below(90) as f32;
            let near = paragraph.rows_between(from, to);
            for (row, [top, end]) in places.iter().enumerate() {
                let is_there = *top < to && *end > from;
                assert!(
                    !is_there || near.contains(&row),
                    "{row} in {from}..{to}: {near:?}"
                );
            }
        }
    }
}

#[test]
fn a_mark_stands_before_the_letters_on_their_side() {
    let (mut system, mut scene) = (with_every_font(), Scene::new());
    let item = |text: &str| StyledLine {
        look: LineLook {
            indent: 2.0,
            mark: Some(LineMark {
                letters: "1.".into(),
                look: Span::default(),
                scale: 1.0,
                takes_taps: true,
            }),
            ..LineLook::default()
        },
        ..plain(text)
    };
    let width = Some(200.0);
    let mut from_left = of_lines(&mut system, vec![item("crab crab")], width);
    let [x, ..] = system.caret(&from_left, 0.into());
    assert_eq!(x, 32.0, "two letters of 16 points");
    let glyphs = emitted(&mut system, &mut scene, &from_left);
    let ends = |glyph: &EmittedGlyph| [glyph.rect.x, glyph.rect.x + glyph.rect.w];
    assert!(
        ends(&glyphs[0])[0] > 0.0 && ends(&glyphs[1])[1] < 32.0,
        "the number is before them"
    );
    let letters = glyphs.len() - 2;
    assert!(glyphs[2..].iter().all(|glyph| glyph.rect.x >= 31.0) && letters == 8);

    let from_right = of_lines(&mut system, vec![item("שלום")], width);
    let [x, ..] = system.caret(&from_right, 0.into());
    assert_eq!(x, 168.0);
    let glyphs = emitted(&mut system, &mut scene, &from_right);
    assert!(glyphs[..2].iter().all(|glyph| glyph.rect.x > 168.0));

    system.mirror(&mut from_left, true);
    let [x, ..] = system.caret(&from_left, 0.into());
    assert!(
        x < 168.0 && x > 60.0,
        "it stands at the right, and still runs from the left: {x}"
    );
}

#[test]
fn what_is_selected_over_several_lines_leaves_no_gap() {
    let mut system = with_every_font();
    let heading = LineLook {
        scale: 2.0,
        above: 1.0,
        ..LineLook::default()
    };
    let lines = vec![
        plain("one"),
        StyledLine {
            look: heading,
            ..plain("Two")
        },
        plain(""),
        plain("four"),
    ];
    let paragraph = of_lines(&mut system, lines, Some(300.0));
    let rects = covered(&system, &paragraph, 1..10);
    let tops: Vec<[f32; 2]> = rects.iter().map(|rect| [rect.y, rect.y + rect.h]).collect();
    assert_eq!(
        tops,
        [[0.0, 36.0], [36.0, 76.0], [76.0, 96.0], [96.0, 116.0]]
    );
    assert!(rects[..3].iter().all(|rect| rect.x + rect.w == 300.0));
    assert!(rects[0].x > 0.0 && rects[1..].iter().all(|rect| rect.x == 0.0));
    assert!(
        rects[3].w > 0.0 && rects[3].w < 40.0,
        "up to a letter of the last"
    );
}

#[test]
fn a_color_and_a_size_of_the_text_reach_its_lines() {
    let (mut system, mut scene) = (with_every_font(), Scene::new());
    let own = Rgba::rgb(200, 0, 0);
    let look = |color| LineLook {
        letters: Span {
            color,
            ..Span::default()
        },
        ..LineLook::default()
    };
    let lines = vec![
        plain("crab"),
        StyledLine {
            look: look(Some(own)),
            ..plain("crab")
        },
    ];
    let mut paragraph = of_lines(&mut system, lines, None);
    let blue = Rgba::rgb(0, 0, 200);
    assert!(system.recolor(&mut paragraph, blue));
    let glyphs = emitted(&mut system, &mut scene, &paragraph);
    let colors = glyphs.iter().map(|glyph| super::mask(glyph.ink).color);
    assert_eq!(colors.collect::<Vec<_>>(), [[blue; 4], [own; 4]].concat());
    let (width, height) = paragraph.extent();
    let larger = crate::TextStyle {
        size: 32.0,
        line_height: Some(40.0),
        ..paragraph.style()
    };
    system.restyle(&mut paragraph, larger);
    let (twice, tall) = paragraph.extent();
    assert!(
        twice > 1.8 * width && tall == 2.0 * height,
        "{width} {height}, {twice} {tall}"
    );
}
