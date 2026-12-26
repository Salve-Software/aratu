//! Text and icons.

use aratu_layout::Axis;
use aratu_scene::Rgba;
use aratu_text::{Align as TextAlign, FontFamily, Icon, LineBreaks, TextStyle, Weight};

use super::props::{IntoProp, Prop};
use super::{Element, flex};
use crate::rich::Span;

pub(crate) enum TextContent {
    Text(Prop<String>),
    Icon(Box<Prop<Icon>>),
    Spans(Box<Prop<Vec<Span>>>),
}

pub(crate) struct TextSpec {
    pub(crate) content: TextContent,
    pub(crate) size: f32,
    pub(crate) line_height: Option<f32>,
    pub(crate) color: Prop<Rgba>,
    pub(crate) weight: Weight,
    pub(crate) italic: bool,
    pub(crate) align: TextAlign,
    pub(crate) max_lines: Option<u32>,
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
            max_lines: self.max_lines,
            has_ellipsis: !face.is_some_and(|face| face.drops_ellipsis),
            letter_spacing: face.map_or(0.0, |face| face.letter_spacing),
            tabular: face.is_some_and(|face| face.tabular),
            ..TextStyle::new(self.size, Rgba::TRANSPARENT)
        }
    }
}

#[track_caller]
pub fn text<Kind>(content: impl IntoProp<String, Kind>) -> Element {
    text_element(TextContent::Text(content.into_prop().0), 16.0)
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
        weight: Weight::REGULAR,
        italic: false,
        align: TextAlign::Start,
        max_lines: None,
        typeface: None,
    });
    element
}

impl Element {
    pub(crate) fn update_typeface(mut self, change: impl FnOnce(&mut TypefaceSpec)) -> Self {
        if let Some(text) = &mut self.text {
            change(text.typeface.get_or_insert_default());
        }
        self
    }

    /// Sets the font family. The system's fonts are used for the characters it lacks.
    pub fn font(self, family: &'static FontFamily) -> Self {
        self.update_typeface(|face| face.font = Some(family))
    }

    pub fn font_size(mut self, pixels: f32) -> Self {
        if let Some(text) = &mut self.text {
            text.size = pixels;
        }
        self
    }

    pub fn color<Kind>(mut self, color: impl IntoProp<Rgba, Kind>) -> Self {
        if let Some(text) = &mut self.text {
            text.color = color.into_prop().0;
        }
        self
    }

    /// Sets the distance between baselines, in points. Without it lines are as tall as their font,
    /// as in the system's own texts.
    pub fn line_height(mut self, pixels: f32) -> Self {
        if let Some(text) = &mut self.text {
            text.line_height = Some(pixels);
        }
        self
    }

    pub fn weight(mut self, weight: Weight) -> Self {
        if let Some(text) = &mut self.text {
            text.weight = weight;
        }
        self
    }

    pub fn bold(self) -> Self {
        self.weight(Weight::BOLD)
    }

    pub fn italic(mut self) -> Self {
        if let Some(text) = &mut self.text {
            text.italic = true;
        }
        self
    }

    /// Adds space between characters, in points; it can be negative.
    pub fn letter_spacing(self, points: f32) -> Self {
        self.update_typeface(|face| face.letter_spacing = points)
    }

    /// Gives all digits the same width, so that a changing number does not move.
    pub fn tabular_figures(self) -> Self {
        self.update_typeface(|face| face.tabular = true)
    }

    /// Aligns the lines inside the width of the element.
    pub fn text_align(mut self, align: TextAlign) -> Self {
        if let Some(text) = &mut self.text {
            text.align = align;
        }
        self
    }

    /// Places the lines in an element that is taller than them. By default they start at its top.
    pub fn text_align_vertical(self, align: TextAlign) -> Self {
        self.update_typeface(|face| face.vertical_align = align)
    }

    /// Places the letters in lines that a `line_height` makes taller than their font. By default they
    /// are in the middle.
    pub fn line_align(self, align: TextAlign) -> Self {
        self.update_typeface(|face| face.line_align = Some(align))
    }

    /// Keeps the lines whole pixels above the last one, as a `UILabel` does. By default each is at
    /// its nearest pixel, and stays there as others come after it.
    pub fn snap_lines_to_last(self) -> Self {
        self.update_typeface(|face| face.snaps_to_last_line = true)
    }

    /// Starts each letter at a whole pixel, as a `TextView` does. By default letters stand between
    /// pixels too, closer to where their font has them.
    pub fn snap_letters(self) -> Self {
        self.update_typeface(|face| face.snaps_letters = true)
    }

    /// Chooses the lines of a paragraph together, for them to end near each other. A `TextView`
    /// does it. By default each line takes all the words that fit in it.
    pub fn optimal_line_breaks(self) -> Self {
        self.update_typeface(|face| face.line_breaks = LineBreaks::Optimal)
    }

    /// Widens the spaces of each line that wraps, for it to reach both sides. The last line of a
    /// paragraph is where `text_align` places it.
    pub fn justified(self) -> Self {
        self.update_typeface(|face| face.justifies = true)
    }

    /// Limits the number of lines. A text ends with an ellipsis; a field scrolls.
    pub fn max_lines(mut self, lines: u32) -> Self {
        if let Some(text) = &mut self.text {
            text.max_lines = Some(lines.max(1));
        }
        self
    }

    /// Ends a text that has more than `max_lines` after the last word that fits, with no ellipsis.
    pub fn without_ellipsis(self) -> Self {
        self.update_typeface(|face| face.drops_ellipsis = true)
    }
}
