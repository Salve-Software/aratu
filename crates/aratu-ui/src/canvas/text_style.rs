//! How a text on a canvas looks, and how it lies to its point.

use aratu_text::{Align as TextAlign, FontFamily, Weight};

/// How a text on a canvas looks and lies to its point, by the names that a `text` element has for
/// it. A size alone is a style too, and one that is used again may be a `const`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextStyle {
    size: f32,
    max_text_scale: f32,
    family: Option<&'static FontFamily>,
    weight: Weight,
    is_italic: bool,
    has_tabular_figures: bool,
    letter_spacing: f32,
    line_height: Option<f32>,
    pub(super) align: TextAlign,
    pub(super) vertical_align: Option<TextAlign>,
    pub(super) max_width: Option<f32>,
    max_lines: Option<u32>,
    has_ellipsis: bool,
}

impl From<f32> for TextStyle {
    fn from(size: f32) -> Self {
        Self::new(size)
    }
}

impl TextStyle {
    /// A size in points, before the text size that the user chose in the system. The text starts at
    /// its point, on its baseline.
    pub const fn new(size: f32) -> Self {
        Self {
            size,
            max_text_scale: f32::INFINITY,
            family: None,
            weight: Weight::REGULAR,
            is_italic: false,
            has_tabular_figures: false,
            letter_spacing: 0.0,
            line_height: None,
            align: TextAlign::Start,
            vertical_align: None,
            max_width: None,
            max_lines: None,
            has_ellipsis: true,
        }
    }

    /// Limits how much the text grows for a user who asks the system for large text, in a drawing that
    /// does not grow with it: 1.3 is a third more at most, and 1 as it is written.
    pub const fn max_text_scale(mut self, scale: f32) -> Self {
        debug_assert!(
            scale >= 1.0,
            "a text is written at a scale of 1, and no bound makes it smaller"
        );
        self.max_text_scale = scale;
        self
    }

    /// Sets the font family. The system's fonts are used for the characters it lacks.
    pub const fn font(mut self, family: &'static FontFamily) -> Self {
        self.family = Some(family);
        self
    }

    pub const fn weight(mut self, weight: Weight) -> Self {
        self.weight = weight;
        self
    }

    pub const fn bold(self) -> Self {
        self.weight(Weight::BOLD)
    }

    pub const fn italic(mut self) -> Self {
        self.is_italic = true;
        self
    }

    /// Adds space between characters, in points; it can be negative.
    pub const fn letter_spacing(mut self, points: f32) -> Self {
        self.letter_spacing = points;
        self
    }

    /// Gives all digits the same width, so that a changing number does not move.
    pub const fn tabular_figures(mut self) -> Self {
        self.has_tabular_figures = true;
        self
    }

    /// Sets the distance between baselines, in points. Without it lines are as tall as their font.
    pub const fn line_height(mut self, points: f32) -> Self {
        self.line_height = Some(points);
        self
    }

    /// Places the left side, the middle or the right side of the text at its point: `Start`, `Center`
    /// or `End`, also of a text that is written from right to left.
    pub const fn text_align(mut self, align: TextAlign) -> Self {
        self.align = align;
        self
    }

    /// Places the top, the middle or the bottom of the text at its point, not the baseline of its
    /// first line: with `Start` it is under the point, and with `End` over it.
    pub const fn text_align_vertical(mut self, align: TextAlign) -> Self {
        self.vertical_align = Some(align);
        self
    }

    /// Wraps the lines that would be wider than this, in points.
    pub const fn max_width(mut self, points: f32) -> Self {
        self.max_width = Some(points);
        self
    }

    /// Limits the number of lines. A text that goes on ends with an ellipsis.
    pub const fn max_lines(mut self, lines: u32) -> Self {
        self.max_lines = Some(if lines == 0 { 1 } else { lines });
        self
    }

    /// Ends a text that has more than `max_lines` after the last word that fits, with no ellipsis.
    pub const fn without_ellipsis(mut self) -> Self {
        self.has_ellipsis = false;
        self
    }

    pub(super) fn scaled(&self, by: f32) -> aratu_text::TextStyle {
        let by = by.min(self.max_text_scale);
        aratu_text::TextStyle {
            family: self.family,
            line_height: self.line_height.map(|height| height * by),
            weight: self.weight,
            italic: self.is_italic,
            align: self.align,
            max_lines: self.max_lines,
            has_ellipsis: self.has_ellipsis,
            letter_spacing: self.letter_spacing * by,
            tabular: self.has_tabular_figures,
            ..aratu_text::TextStyle::new(self.size * by, aratu_scene::Rgba::BLACK)
        }
    }
}
