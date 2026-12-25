//! Tiles that another thread draws before they are in sight.

use aratu_raster::{Part, Raster, Surface};
use aratu_scene::{Placement, Rgba};

use crate::tiles::Sheet;

/// A part of a tile for another thread to draw, or only a buffer for it to make.
pub struct Errand<B> {
    pub(crate) sheet: Sheet<B>,
    pub(crate) drawing: Option<(Raster, Vec<(u32, Placement)>)>,
}

impl<B> Errand<B> {
    /// Returns the size of its buffer.
    pub fn size(&self) -> [u32; 2] {
        self.sheet.area.size()
    }

    /// Returns its buffer, or the place for it as long as it is to be made.
    pub fn buffer(&mut self) -> &mut Option<B> {
        &mut self.sheet.buffer
    }

    /// Returns whether there is something to draw, and not only a buffer to make.
    pub fn has_drawing(&self) -> bool {
        self.drawing.is_some()
    }

    /// Draws what is asked for into the pixels of its buffer.
    pub fn draw(&mut self, surface: &mut impl Surface) {
        let Some((raster, layers)) = &mut self.drawing else {
            return;
        };
        let part = Part {
            layers,
            clear: Rgba::TRANSPARENT,
            over: None,
            corner: self.sheet.area.origin(),
            area: self.sheet.take_stale(),
        };
        raster.draw_apart(surface, &part);
    }
}
