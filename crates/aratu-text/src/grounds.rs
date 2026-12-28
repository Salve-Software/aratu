//! What is painted behind the letters of a text.

use std::ops::Range;

use aratu_scene::{Rect, Rgba};

use crate::{Paragraph, TextSystem};

// In letters of the text.
const PAST_THE_LETTERS: f32 = 0.12;
const RADIUS: f32 = 0.22;

/// A color behind letters, with round corners.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Ground {
    pub color: Rgba,
    pub radius: f32,
}

impl TextSystem {
    /// Calls `each` with what is behind the letters of some rows, for those that have a ground.
    pub fn grounds(
        &self,
        paragraph: &Paragraph,
        rows: Range<usize>,
        each: &mut dyn FnMut(Rect, Ground),
    ) {
        if let Some(lines) = &paragraph.styled {
            return lines.grounds(self, rows, each);
        }
        let (size, height) = (paragraph.font_size(), paragraph.line_height());
        let (past, across) = (PAST_THE_LETTERS * size, paragraph.alignment());
        let mut from = 0;
        for (end, span) in paragraph.content.spans.iter() {
            let bytes = std::mem::replace(&mut from, *end)..*end;
            let Some(color) = span.ground else {
                continue;
            };
            self.highlight(paragraph, bytes, |rect| {
                let row = (rect.y / height).round() as usize;
                let [first, last] = paragraph.lines.sides_of_row(row, across);
                let (left, right) = (rect.x.max(first), (rect.x + rect.w).min(last));
                if rows.contains(&row) && left < right {
                    let rect = Rect::new(left - past, rect.y, right - left + 2.0 * past, rect.h);
                    let radius = RADIUS * size;
                    each(rect, Ground { color, radius });
                }
            });
        }
    }
}
