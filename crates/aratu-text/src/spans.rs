use aratu_fonts::FontFamily;
use aratu_scene::Rgba;

use crate::{Icon, TextStyle, Weight};

/// The style of a part of a text; `None` keeps the style of the text. An `icon` replaces the
/// characters of the span.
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
    pub(crate) fn apply_to(&self, style: TextStyle) -> TextStyle {
        TextStyle {
            family: self.family.or(style.family),
            weight: self.weight.unwrap_or(style.weight),
            italic: self.italic.unwrap_or(style.italic),
            ..style
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Spans {
    pub all: Vec<(usize, Span)>,
    pub ends: Vec<u32>,
}

impl Spans {
    pub(crate) fn at_glyph(&self, glyph: usize) -> Option<&Span> {
        let at = self.ends.partition_point(|end| *end as usize <= glyph);
        let (_, span) = self.all.get(at).or(self.all.last())?;
        Some(span)
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Decoration {
    pub row: usize,
    pub baseline: i32,
    pub is_strike: bool,
    pub from: f32,
    pub to: f32,
    pub color: Rgba,
}

impl Decoration {
    pub(crate) fn merge_into(self, bars: &mut Vec<Self>) {
        let goes_on = |last: &&mut Self| {
            let same =
                (last.row, last.is_strike, last.color) == (self.row, self.is_strike, self.color);
            same && (last.to - self.from).abs() < 0.5
        };
        match bars.iter_mut().rev().take(2).find(goes_on) {
            Some(last) => last.to = self.to,
            None => bars.push(self),
        }
    }
}
