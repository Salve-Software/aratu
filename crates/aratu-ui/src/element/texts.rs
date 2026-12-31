//! Text and icons.

use std::num::NonZeroU32;

use aratu_layout::Axis;
use aratu_scene::Rgba;
use aratu_text::{Align as TextAlign, FontFamily, Icon, LineBreaks, TextStyle, Weight};

use super::props::{IntoProp, IntoText, Prop, PropBox};
use super::{Element, flex};
use crate::rich::Parts;

pub(crate) enum TextContent {
    Text(Prop<String>),
    Icon(Box<Prop<Icon>>),
    Parts(Box<Parts>),
}

// In thousandths: a text that is described and one that is mounted have two bytes left for it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MaxTextScale(u16);

impl MaxTextScale {
    const NONE: Self = Self(u16::MAX);

    fn new(scale: f32) -> Self {
        Self((scale * 1_000.0).round() as u16)
    }

    pub(crate) fn limit(self, scale: f32) -> f32 {
        scale.min(f32::from(self.0) / 1_000.0)
    }
}

pub(crate) struct TextSpec {
    pub(crate) content: TextContent,
    pub(crate) size: f32,
    pub(crate) line_height: Option<f32>,
    pub(crate) color: Prop<Rgba>,
    pub(crate) has_color: bool,
    pub(crate) weight: Weight,
    pub(crate) italic: bool,
    pub(crate) align: TextAlign,
    pub(crate) max_lines: Option<NonZeroU32>,
    pub(crate) max_scale: MaxTextScale,
    pub(crate) typeface: Option<Box<TypefaceSpec>>,
}

#[derive(Default)]
pub(crate) struct TypefaceSpec {
    pub(crate) font: Option<&'static FontFamily>,
    pub(crate) letter_spacing: f32,
    pub(crate) tabular: bool,
    pub(crate) line_align: Option<TextAlign>,
    pub(crate) vertical_align: TextAlign,
    pub(crate) snaps_to_last_line: bool,
    pub(crate) snaps_letters: bool,
    pub(crate) line_breaks: LineBreaks,
    pub(crate) justifies: bool,
    pub(crate) drops_ellipsis: bool,
    pub(crate) tint: Option<Prop<Rgba>>,
    pub(crate) selection_color: Option<Prop<Rgba>>,
}

impl TextSpec {
    pub(crate) fn has_parts(&self) -> bool {
        matches!(self.content, TextContent::Parts(_))
    }

    // With the sizes as written, before the scale that the user chose.
    pub(crate) fn style(&self) -> TextStyle {
        let face = self.typeface.as_deref();
        let line_align = face.and_then(|face| face.line_align);
        TextStyle {
            family: face.and_then(|face| face.font),
            line_height: self.line_height,
            weight: self.weight,
            italic: self.italic,
            align: self.align,
            line_align: line_align.unwrap_or(TextAlign::Center),
            vertical_align: face.map_or(TextAlign::Start, |face| face.vertical_align),
            snaps_to_last_line: face.is_some_and(|face| face.snaps_to_last_line),
            snaps_letters: face.is_some_and(|face| face.snaps_letters),
            line_breaks: face.map_or(LineBreaks::Greedy, |face| face.line_breaks),
            justifies: face.is_some_and(|face| face.justifies),
            max_lines: self.max_lines.map(NonZeroU32::get),
            has_ellipsis: !face.is_some_and(|face| face.drops_ellipsis),
            letter_spacing: face.map_or(0.0, |face| face.letter_spacing),
            tabular: face.is_some_and(|face| face.tabular),
            ..TextStyle::new(self.size, Rgba::TRANSPARENT)
        }
    }
}

/// A line or a paragraph. It takes no room while it is `None`.
#[track_caller]
pub fn text<Kind>(content: impl IntoText<Kind>) -> Element {
    let (words, is_none) = content.into_text_if_any();
    let mut element = text_element(TextContent::Text(words.0), 16.0);
    if let Some(PropBox(is_none)) = is_none {
        element.hide_when(is_none);
    }
    element
}

/// An icon in one `color`. Its side is the `font_size`, 24 by default.
#[track_caller]
pub fn icon<Kind>(icon: impl IntoProp<Icon, Kind>) -> Element {
    text_element(TextContent::Icon(Box::new(icon.into_prop().0)), 24.0)
}

#[track_caller]
pub(crate) fn text_element(content: TextContent, size: f32) -> Element {
    let mut element = flex(Axis::Horizontal);
    element.text = Some(TextSpec {
        content,
        size,
        line_height: None,
        color: Prop::Fixed(Rgba::BLACK),
        has_color: false,
        weight: Weight::REGULAR,
        italic: false,
        align: TextAlign::Start,
        max_lines: None,
        max_scale: MaxTextScale::NONE,
        typeface: None,
    });
    element
}

impl Element {
    /// Sets the font family. The system's fonts are used for the characters it lacks.
    pub fn font(self, family: &'static FontFamily) -> Self {
        self.with_typeface("font", |face| face.font = Some(family))
    }

    pub fn font_size(self, pixels: f32) -> Self {
        self.with_text("font_size", |text| text.size = pixels)
    }

    /// Limits how much a text or an icon grows for a user who asks the system for large text, in a place
    /// that does not grow with it: 1.3 is a third more at most, and 1 as it is written.
    pub fn max_text_scale(self, scale: f32) -> Self {
        debug_assert!(
            scale >= 1.0,
            "`max_text_scale({scale})` would have the element made at {} smaller than it is written, \
             which is 1",
            self.source
        );
        self.with_text("max_text_scale", |text| {
            text.max_scale = MaxTextScale::new(scale);
        })
    }

    pub fn color<Kind>(self, color: impl IntoProp<Rgba, Kind>) -> Self {
        self.with_text("color", |text| {
            text.color = color.into_prop().0;
            text.has_color = true;
        })
    }

    /// Sets the distance between baselines, in points. Without it lines are as tall as their font,
    /// as in the system's own texts.
    pub fn line_height(self, pixels: f32) -> Self {
        self.with_text("line_height", |text| text.line_height = Some(pixels))
    }

    pub fn weight(self, weight: Weight) -> Self {
        self.with_text("weight", |text| text.weight = weight)
    }

    pub fn bold(self) -> Self {
        self.with_text("bold", |text| text.weight = Weight::BOLD)
    }

    pub fn italic(self) -> Self {
        self.with_text("italic", |text| text.italic = true)
    }

    /// Adds space between characters, in points; it can be negative.
    pub fn letter_spacing(self, points: f32) -> Self {
        self.with_typeface("letter_spacing", |face| face.letter_spacing = points)
    }

    /// Gives all digits the same width, so that a changing number does not move.
    pub fn tabular_figures(self) -> Self {
        self.with_typeface("tabular_figures", |face| face.tabular = true)
    }

    /// Aligns the lines inside the width of the element.
    pub fn text_align(self, align: TextAlign) -> Self {
        self.with_text("text_align", |text| text.align = align)
    }

    /// Places the lines in an element that is taller than them. By default they start at its top.
    pub fn text_align_vertical(self, align: TextAlign) -> Self {
        self.with_typeface("text_align_vertical", |face| face.vertical_align = align)
    }

    /// Places the letters in lines that a `line_height` makes taller than their font. By default they
    /// are in the middle.
    pub fn line_align(self, align: TextAlign) -> Self {
        self.with_typeface("line_align", |face| face.line_align = Some(align))
    }

    /// Keeps the lines whole pixels above the last one, as a `UILabel` does. By default each is at
    /// its nearest pixel, and stays there as others come after it.
    pub fn snap_lines_to_last(self) -> Self {
        self.with_typeface("snap_lines_to_last", |face| face.snaps_to_last_line = true)
    }

    /// Starts each letter at a whole pixel, as a `TextView` does. By default letters stand between
    /// pixels too, closer to where their font has them.
    pub fn snap_letters(self) -> Self {
        self.with_typeface("snap_letters", |face| face.snaps_letters = true)
    }

    /// Chooses the lines of a paragraph together, for them to end near each other. A `TextView`
    /// does it. By default each line takes all the words that fit in it.
    pub fn optimal_line_breaks(self) -> Self {
        self.with_typeface("optimal_line_breaks", |face| {
            face.line_breaks = LineBreaks::Optimal;
        })
    }

    /// Widens the spaces of each line that wraps, for it to reach both sides. The last line of a
    /// paragraph is where `text_align` places it.
    pub fn justified(self) -> Self {
        self.with_typeface("justified", |face| face.justifies = true)
    }

    /// Limits the number of lines. A text ends with an ellipsis; a field scrolls, and has at most three fifths of
    /// what the keyboard leaves of the window.
    pub fn max_lines(self, lines: u32) -> Self {
        let lines = NonZeroU32::new(lines).unwrap_or(NonZeroU32::MIN);
        self.with_text("max_lines", |text| text.max_lines = Some(lines))
    }

    /// Ends a text that has more than `max_lines` after the last word that fits, with no ellipsis.
    pub fn without_ellipsis(self) -> Self {
        self.with_typeface("without_ellipsis", |face| face.drops_ellipsis = true)
    }
}
