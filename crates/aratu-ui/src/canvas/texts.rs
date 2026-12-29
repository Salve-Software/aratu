//! The texts of a canvas, laid out and in pixels. One that was in the last drawing is not made again,
//! and another takes the memory of one that is gone.

use std::ops::Range;
use std::sync::Arc;

use aratu_layout::{round_height_up, round_width_up};
use aratu_scene::{Rect, Rgba};
use aratu_text::{Align, Paragraph, PixelArea, TextSystem};
use aratu_vector::{Bitmap, Group, Item, Texels};

use super::kept::Letters;
use super::text_style::TextStyle;
use crate::host::environment::UserLetters;

const MOST_WHOLE_ROWS: usize = 4;
const MOST_SPARES: usize = 8;

// Those used in this drawing come first, and then the ones of the last, in the order of their use.
#[derive(Default)]
pub(super) struct Texts {
    all: Vec<Written>,
    used: usize,
    spares: Vec<Written>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct LayoutScales {
    pub(super) letters: UserLetters,
    pub(super) pixels_per_point: f32,
}

pub(super) struct Written {
    style: TextStyle,
    paragraph: Paragraph,
    pub(super) size: [f32; 2],
    said: Option<Arc<str>>,
    levels: Arc<Vec<u8>>,
    drawn: Option<Drawn>,
}

struct Drawn {
    letters: Picture,
    pictures: Vec<(Picture, Arc<Vec<u8>>)>,
    cut_for: Option<Spot>,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Spot {
    pub(super) corner: [i32; 2],
    pub(super) view: [i32; 2],
}

#[derive(Clone, Copy)]
struct Picture {
    corner: [i32; 2],
    size: [u32; 2],
}

impl From<PixelArea> for Picture {
    fn from([corner, end]: PixelArea) -> Self {
        let size = [0, 1].map(|side| (end[side] - corner[side]) as u32);
        Self { corner, size }
    }
}

impl Texts {
    pub(super) fn clear(&mut self) {
        self.all.clear();
        self.used = 0;
    }

    pub(super) fn end(&mut self) {
        self.spares.extend(self.all.drain(self.used..));
        self.spares.truncate(MOST_SPARES);
        self.used = 0;
    }

    pub(super) fn find(
        &mut self,
        (text, style, ink): (&str, &TextStyle, Option<Rgba>),
        scales: LayoutScales,
        letters: &mut Letters,
    ) -> &mut Written {
        let is_it = |it: &Written| it.style == *style && it.paragraph.text() == text;
        let at = self.known(is_it, ink).unwrap_or_else(|| {
            let mut written = self.spares.pop().unwrap_or_else(|| Written::new(*style));
            letters.with(|system| written.lay_out(system, text, style, scales));
            self.all.push(written);
            self.use_next(self.all.len() - 1)
        });
        &mut self.all[at]
    }

    fn known(&mut self, is_it: impl Fn(&Written) -> bool, ink: Option<Rgba>) -> Option<usize> {
        let used = self.used;
        if self.all.get(used).is_some_and(&is_it) {
            return Some(self.use_next(used));
        }
        let is_it_in_ink = |it: &Written| {
            let is_free = it.drawn.is_none() || ink.is_none();
            is_it(it) && (is_free || ink == Some(it.paragraph.color()))
        };
        let again = self.all[..used].iter().rposition(is_it_in_ink);
        again.or_else(|| {
            let past = self.all[used..].iter().position(is_it)?;
            Some(self.use_next(used + past))
        })
    }

    fn use_next(&mut self, at: usize) -> usize {
        let used = self.used;
        if at != used {
            self.all.swap(at, used);
        }
        self.used += 1;
        used
    }
}

impl Written {
    fn new(style: TextStyle) -> Self {
        Self {
            style,
            paragraph: Paragraph::new(style.scaled(1.0)),
            size: [0.0; 2],
            said: None,
            levels: Arc::default(),
            drawn: None,
        }
    }

    pub(super) fn laid_out(
        text: &str,
        style: &TextStyle,
        scales: LayoutScales,
        letters: &mut Letters,
    ) -> Self {
        let mut written = Self::new(*style);
        letters.with(|system| written.lay_out(system, text, style, scales));
        written
    }

    fn lay_out(
        &mut self,
        system: &mut TextSystem,
        text: &str,
        style: &TextStyle,
        scales: LayoutScales,
    ) {
        let scale = scales.pixels_per_point;
        let paragraph = &mut self.paragraph;
        system.rewrite(paragraph, text, style.scaled(scales.letters.scale));
        let max_width = style.max_width.map(|width| width.max(0.0));
        let (width, height) = system.size_at(paragraph, max_width);
        let (width, height) = (round_width_up(width, scale), round_height_up(height, scale));
        system.set_width(paragraph, Some(width));
        self.size = [width, height];
        self.style = *style;
        self.said = None;
        self.drawn = None;
    }

    // Returns the pixel at the corner of the text, and the box around it. A baseline goes to the
    // pixel nearest to its point.
    pub(super) fn place_at(&self, at: [f32; 2], scale: f32) -> ([i32; 2], Rect) {
        let pixel = |points: f32| (points * scale).round() as i32;
        let [width, height] = self.size;
        let left = at[0] - width * part_before(self.style.align);
        let (top, first_row) = if let Some(align) = self.style.vertical_align {
            let top = at[1] - height * part_before(align);
            (top, pixel(top))
        } else {
            let baseline = self.paragraph.baseline();
            let first_row = pixel(at[1]).saturating_sub(pixel(baseline));
            (at[1] - baseline, first_row)
        };
        (
            [pixel(left), first_row],
            Rect::new(left, top, width, height),
        )
    }

    pub(super) fn is_seen_at(&self, Spot { corner, view }: Spot, scale: f32) -> bool {
        let row = self.paragraph.line_height() * scale;
        (0..2).all(|side| {
            let (from, length) = (corner[side] as f32, self.size[side] * scale);
            from - row < view[side] as f32 && from + length + row > 0.0
        })
    }

    pub(super) fn draw(&mut self, letters: &mut Letters, spot: Spot, scale: f32, ink: Rgba) {
        let paragraph = &mut self.paragraph;
        if paragraph.color() != ink && letters.with(|system| system.recolor(paragraph, ink)) {
            self.drawn = None;
        }
        let is_right = |drawn: &Drawn| drawn.cut_for.is_none_or(|cut_for| cut_for == spot);
        if self.drawn.as_ref().is_some_and(is_right) {
            return;
        }
        let Spot { corner, view } = spot;
        let rows = self.rows_in(corner[1], view[1], scale);
        let area = [[0; 2], view];
        let area = area.map(|end| [0, 1].map(|side| i32::saturating_sub(end[side], corner[side])));
        let memory = Arc::get_mut(&mut self.levels).map(std::mem::take);
        let all = rows == (0..self.paragraph.rows());
        let drawn = letters.with(|system| {
            system.draw(
                &self.paragraph,
                rows,
                scale,
                area,
                memory.unwrap_or_default(),
            )
        });
        match Arc::get_mut(&mut self.levels) {
            Some(levels) => *levels = drawn.levels,
            None => self.levels = Arc::new(drawn.levels),
        }
        let pictures = drawn.pictures.into_iter().map(|(area, image)| {
            let place = Picture::from(area);
            (place, aratu_image::resize(&image, place.size).own_pixels())
        });
        self.drawn = Some(Drawn {
            letters: drawn.area.into(),
            pictures: pictures.collect(),
            cut_for: (!(all && drawn.is_whole)).then_some(spot),
        });
        let text = self.paragraph.text();
        self.said.get_or_insert_with(|| text.into());
    }

    // Letters may be taller than their row, but not by another one.
    fn rows_in(&self, top: i32, view: i32, scale: f32) -> Range<usize> {
        let rows = self.paragraph.rows();
        if rows <= MOST_WHOLE_ROWS {
            return 0..rows;
        }
        let row_at = |y: i32| y.saturating_sub(top) as f32 / (self.paragraph.line_height() * scale);
        let first = (row_at(0).max(0.0) as usize).saturating_sub(1);
        let end = (row_at(view).max(0.0) as usize).saturating_add(2);
        first.min(rows)..end.min(rows)
    }

    pub(super) fn item(
        &self,
        corner: [i32; 2],
        scale: f32,
        (paint, opacity): (aratu_vector::Paint, f32),
    ) -> Option<Item> {
        let drawn = self.drawn.as_ref()?;
        let mut text = self.said.clone();
        let mut bitmap = |place: &Picture, texels: Texels| {
            Item::Bitmap(Bitmap {
                at: [0, 1].map(|side| (corner[side] + place.corner[side]) as f32 / scale),
                size: place.size,
                texels,
                text: text.take(),
            })
        };
        let letters = (!self.levels.is_empty()).then(|| {
            let levels = Arc::clone(&self.levels);
            let texels = Texels::Coverage {
                levels,
                paint,
                opacity,
            };
            bitmap(&drawn.letters, texels)
        });
        if drawn.pictures.is_empty() {
            return letters;
        }
        let pictures = drawn.pictures.iter();
        let pictures =
            pictures.map(|(place, texels)| bitmap(place, Texels::Colors(Arc::clone(texels))));
        let items = letters.into_iter().chain(pictures).collect();
        Some(Item::Group(Group::new(items)))
    }
}

fn part_before(align: Align) -> f32 {
    match align {
        Align::Start => 0.0,
        Align::Center => 0.5,
        Align::End => 1.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCALES: LayoutScales = LayoutScales {
        letters: UserLetters::AS_WRITTEN,
        pixels_per_point: 2.0,
    };

    fn draw(texts: &mut Texts, letters: &mut Letters, words: &str, ink: Rgba) -> *const Vec<u8> {
        let style = TextStyle::new(12.0);
        let written = texts.find((words, &style, Some(ink)), SCALES, letters);
        let spot = Spot {
            corner: [10, 10],
            view: [400, 300],
        };
        written.draw(letters, spot, 2.0, ink);
        Arc::as_ptr(&written.levels)
    }

    #[test]
    fn a_text_that_stays_is_not_drawn_again_and_another_takes_the_memory_of_one_before() {
        let (mut texts, mut letters) = (Texts::default(), Letters::OfImage(2.0, None));
        let mut seen = Vec::new();
        for round in 0..6 {
            let number = format!("{}", 1_000 + round);
            seen.push(["0h", &number, "6h", "12h"].map(|words| {
                let measured =
                    texts.find((words, &TextStyle::new(12.0), None), SCALES, &mut letters);
                assert!(measured.size[0] > 0.0);
                draw(&mut texts, &mut letters, words, Rgba::BLACK)
            }));
            assert_eq!(
                (texts.all.len(), texts.used),
                (4 + usize::from(round > 0), 4)
            );
            texts.end();
        }
        let [first, .., last] = &seen[..] else {
            panic!("six rounds");
        };
        assert_eq!([first[0], first[2], first[3]], [last[0], last[2], last[3]]);
        assert_eq!((seen[3][1], seen[2][1]), (seen[5][1], seen[4][1]));
        assert_ne!(seen[3][1], seen[2][1], "the last drawing has it still");
    }

    #[test]
    fn a_text_in_two_colors_is_two() {
        let (mut texts, mut letters) = (Texts::default(), Letters::OfImage(2.0, None));
        for _ in 0..3 {
            for ink in [Rgba::BLACK, Rgba::WHITE] {
                draw(&mut texts, &mut letters, "Tide", ink);
            }
            let inks = texts.all.iter().map(|text| text.paragraph.color());
            assert!(inks.eq([Rgba::BLACK, Rgba::WHITE]));
            texts.end();
        }
    }

    #[test]
    fn a_canvas_that_said_much_once_keeps_little_of_it() {
        let (mut texts, mut letters) = (Texts::default(), Letters::OfImage(2.0, None));
        for number in 0..100 {
            draw(&mut texts, &mut letters, &number.to_string(), Rgba::BLACK);
        }
        texts.end();
        texts.end();
        assert_eq!((texts.all.len(), texts.spares.len()), (0, MOST_SPARES));
    }
}
