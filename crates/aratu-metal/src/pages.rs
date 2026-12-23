//! Text runs composed in their color, as pictures that layers show (ADR-0035).

mod compose;
mod pictures;
#[cfg(stills)]
mod sheets;
#[cfg(not(stills))]
mod surfaces;

use aratu_scene::Rgba;

// As wide as a line on a phone's display.
const PAGE_WIDTH: u32 = 1280;
// Keeps filtering from mixing a run with its neighbors.
const MARGIN: u32 = 1;
pub(crate) const MAX_RUN_WIDTH: u32 = PAGE_WIDTH - 2 * MARGIN;

#[cfg(stills)]
pub(crate) type Pages = sheets::Pages;
#[cfg(not(stills))]
pub(crate) type Pages = surfaces::Pages;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct RunGlyph {
    pub(crate) region: [u16; 4],
    pub(crate) at: [u16; 2],
}

#[derive(Clone, Copy)]
pub(crate) struct RunContent<'a> {
    pub(crate) color: Rgba,
    pub(crate) glyphs: &'a [RunGlyph],
    pub(crate) size: [u32; 2],
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RunPlace {
    page: usize,
    region: [u16; 4],
}

pub(crate) fn padded_texels([width, height]: [u32; 2]) -> u64 {
    u64::from(width + 1) * u64::from(height + 1)
}
