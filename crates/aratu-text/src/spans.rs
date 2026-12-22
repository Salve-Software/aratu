//! Parts of a text that are set apart from the rest of it.

use aratu_fonts::FontFamily;
use aratu_scene::Rgba;

use crate::{Icon, TextStyle, Weight};

/// How a part of a text is set; what is not told is as in the text around it. One with an `icon`
/// shows that in the place of its letters.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Span {
    pub family: Option<&'static FontFamily>,
    pub weight: Option<Weight>,
    pub italic: Option<bool>,
    pub color: Option<Rgba>,
    pub icon: Option<Icon>,
    pub underline: bool,
    pub strike: bool,
}

impl Span {
    /// The style of the part in a text of another.
    pub(crate) fn in_text(&self, style: TextStyle) -> TextStyle {
        TextStyle {
            family: self.family.or(style.family),
            weight: self.weight.unwrap_or(style.weight),
            italic: self.italic.unwrap_or(style.italic),
            ..style
        }
    }
}

/// The spans of a text one after the other: the byte each ends before, and the glyph.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Spans {
    pub all: Vec<(usize, Span)>,
    pub ends: Vec<u32>,
}

impl Spans {
    /// The span a glyph is in; past the last, as an ellipsis may be, that.
    pub(crate) fn of(&self, glyph: usize) -> Option<&Span> {
        let at = self.ends.partition_point(|end| *end as usize <= glyph);
        let (_, span) = self.all.get(at).or(self.all.last())?;
        Some(span)
    }
}

/// A line under or through some letters of a row, in pixels, from its left to its right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Bar {
    pub row: usize,
    pub baseline: i32,
    pub strikes: bool,
    pub from: f32,
    pub to: f32,
    pub color: Rgba,
}

impl Bar {
    /// Goes on with a bar of the row that ends where another begins, or starts that one.
    pub(crate) fn join(self, bars: &mut Vec<Self>) {
        let goes_on = |last: &&mut Self| {
            let same = (last.row, last.strikes, last.color) == (self.row, self.strikes, self.color);
            same && (last.to - self.from).abs() < 0.5
        };
        match bars.iter_mut().rev().take(2).find(goes_on) {
            Some(last) => last.to = self.to,
            None => bars.push(self),
        }
    }
}
