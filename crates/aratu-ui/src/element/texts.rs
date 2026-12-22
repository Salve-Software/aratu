//! Texts and icons, and how they are set.

use aratu_layout::Axis;
use aratu_scene::Rgba;
use aratu_text::{Align as TextAlign, FontFamily, Icon, Weight};

use super::props::{IntoProp, Prop};
use super::{Element, flex};
use crate::rich::Span;

/// What a text shows: words, or what fewer do, an icon in their place or parts set apart.
pub(crate) enum Content {
    Words(Prop<String>),
    Icon(Box<Prop<Icon>>),
    Spans(Box<Prop<Vec<Span>>>),
}

pub(crate) struct TextSpec {
    pub(crate) content: Content,
    pub(crate) size: f32,
    pub(crate) line_height: Option<f32>,
    pub(crate) color: Prop<Rgba>,
    pub(crate) weight: Weight,
    pub(crate) italic: bool,
    pub(crate) align: TextAlign,
    pub(crate) max_lines: Option<u32>,
    pub(crate) face: Option<Box<FaceSpec>>,
}

/// How a text is set beyond its size, weight and color, which few are.
#[derive(Default)]
pub(crate) struct FaceSpec {
    pub(crate) font: Option<&'static FontFamily>,
    pub(crate) letter_spacing: f32,
    pub(crate) tabular: bool,
    pub(crate) tint: Option<Rgba>,
}

pub fn text<Kind>(content: impl IntoProp<String, Kind>) -> Element {
    written(Content::Words(content.into_prop().0), 16.0)
}

/// Shows an icon in one `color`, as wide and as tall as its `font_size`, which is 24 if not set.
pub fn icon<Kind>(icon: impl IntoProp<Icon, Kind>) -> Element {
    written(Content::Icon(Box::new(icon.into_prop().0)), 24.0)
}

pub(crate) fn written(content: Content, size: f32) -> Element {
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
        face: None,
    });
    element
}

impl Element {
    pub(crate) fn face(mut self, change: impl FnOnce(&mut FaceSpec)) -> Self {
        if let Some(text) = &mut self.text {
            change(text.face.get_or_insert_default());
        }
        self
    }

    /// Sets the text in fonts the app brings, and what those lack in the system's.
    pub fn font(self, family: &'static FontFamily) -> Self {
        self.face(|face| face.font = Some(family))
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

    /// Distance between baselines; a quarter more than the font size, rounded, when not set.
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

    /// Puts so many points more after each letter, or takes them away.
    pub fn letter_spacing(self, points: f32) -> Self {
        self.face(|face| face.letter_spacing = points)
    }

    /// Has every digit as wide as any other, so that a number that changes stays where it is.
    pub fn tabular_figures(self) -> Self {
        self.face(|face| face.tabular = true)
    }

    /// Where each line of the text sits across the element's width.
    pub fn text_align(mut self, align: TextAlign) -> Self {
        if let Some(text) = &mut self.text {
            text.align = align;
        }
        self
    }

    /// Shows at most `lines` lines, the last with an ellipsis for what is left out; a field scrolls.
    pub fn max_lines(mut self, lines: u32) -> Self {
        if let Some(text) = &mut self.text {
            text.max_lines = Some(lines.max(1));
        }
        self
    }
}
