//! Texts as shapes, for a crate that paints them itself, on any thread and also turned or grown.

use aratu_text::TextSystem;
use aratu_vector::PathCommand;

use super::TextStyle;
use crate::host::labels;

#[doc(hidden)]
pub struct OutlinedTexts(TextSystem);

impl Default for OutlinedTexts {
    fn default() -> Self {
        Self(labels::text_system_apart(1.0))
    }
}

impl OutlinedTexts {
    /// Returns the outlines of a line, from the left end of its baseline on, and how far it goes.
    pub fn line(&mut self, text: &str, style: TextStyle) -> (Vec<PathCommand>, f32) {
        let paragraph = self.0.paragraph(text, style.scaled(1.0));
        let (width, _) = paragraph.extent();
        (self.0.outline(&paragraph), width)
    }
}
