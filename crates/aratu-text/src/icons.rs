//! Drawings set as letters are: the glyphs of a font that is made up as they are asked for.

use aratu_vector::{Affine, Drawing, Rasterizer};
use rustc_hash::FxHashMap;

/// A drawing an app brings as SVG, for `include_str!`: shown as large as a text, and in its color.
#[derive(Clone, Copy, Debug)]
pub struct Icon {
    pub svg: &'static str,
}

impl Icon {
    pub const fn new(svg: &'static str) -> Self {
        Self { svg }
    }

    /// What tells it from others: where its text is.
    fn place(self) -> (usize, usize) {
        (self.svg.as_ptr().addr(), self.svg.len())
    }
}

impl PartialEq for Icon {
    /// Whether it is the same one, whatever is drawn.
    fn eq(&self, other: &Self) -> bool {
        self.place() == other.place()
    }
}

/// The icons shown so far, by number; one that is no SVG draws nothing.
#[derive(Default)]
pub(crate) struct Icons {
    known: FxHashMap<(usize, usize), u16>,
    drawings: Vec<Drawing>,
}

impl Icons {
    pub(crate) fn number(&mut self, icon: Icon) -> u16 {
        *self.known.entry(icon.place()).or_insert_with(|| {
            self.drawings
                .push(Drawing::parse(icon.svg).unwrap_or_default());
            u16::try_from(self.drawings.len() - 1).expect("fewer than 65,536 icons")
        })
    }

    /// Draws an icon in a square so many pixels large, which stands on the baseline.
    pub(crate) fn draw(&self, number: u16, size: f32, across: f32, rasterizer: &mut Rasterizer) {
        let drawing = &self.drawings[usize::from(number)];
        let there = Affine::translate([across, -size]);
        drawing.outline(there.after(&drawing.fit_in([size; 2])), rasterizer);
    }
}
