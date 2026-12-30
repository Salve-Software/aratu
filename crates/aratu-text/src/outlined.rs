//! The outlines of the letters of a paragraph, for a picture in which they are shapes as any others.

use aratu_vector::{Affine, PathCommand};

use crate::emit::place_rows;
use crate::{Paragraph, TextSystem};

// In a point. Letters stand at one of them.
const PLACES: f32 = 16.0;

impl TextSystem {
    /// Returns the outlines of all letters, in points from the left end of the first baseline. Those that
    /// have colors of their own, as emoji, have none.
    pub fn outline(&mut self, paragraph: &Paragraph) -> Vec<PathCommand> {
        let mut steps = Vec::new();
        let (rows, typesetter) = (0..paragraph.rows(), self.typesetter.get_mut());
        let mut first_baseline = None;
        place_rows(typesetter, paragraph, rows, PLACES, |fonts, placed| {
            let first = *first_baseline.get_or_insert(placed.baseline);
            if placed.key.is_blank() {
                return;
            }
            let down = placed.baseline - first + placed.down;
            let there = Affine::translate([placed.left as f32, down as f32]);
            let map = Affine::scale(1.0 / PLACES).after(&there);
            let letter = placed.key.outline(fonts).into_iter();
            steps.extend(letter.map(|step| step.through(&map)));
        });
        steps
    }
}
