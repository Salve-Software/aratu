//! Glyphs, by where they are in the atlas.

use bytemuck::{Pod, Zeroable};

use crate::atlas::Moves;
use crate::{Rgba, Store};

/// Where a glyph comes from in the atlas (in texels) and what color it is painted with.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Pod, Zeroable)]
pub struct GlyphStyle {
    pub atlas: [u16; 4],
    pub color: Rgba,
    pub page: u32,
}

impl GlyphStyle {
    pub const fn new(x: u16, y: u16, w: u16, h: u16, color: Rgba) -> Self {
        Self {
            atlas: [x, y, w, h],
            color,
            page: 0,
        }
    }
}

impl Store<GlyphStyle> {
    /// The atlas region of every glyph, as many times as it is drawn.
    pub(crate) fn regions(&self) -> impl Iterator<Item = [u16; 4]> {
        let regions = self.styles.iter().map(|style| style.atlas);
        regions.filter(|[_, _, width, _]| *width > 0)
    }

    /// Takes the glyphs to where the atlas moved their regions.
    pub(crate) fn follow(&mut self, moves: &Moves) {
        for (slot, style) in self.styles.iter_mut().enumerate() {
            if let Some(moved) = moves.get(style.atlas)
                && moved != style.atlas
            {
                style.atlas = moved;
                self.dirty_styles.mark(slot);
                self.changes = self.changes.saturating_add(1);
            }
        }
    }
}
