//! Text runs composed in their color, as pictures that layers show (ADR-0035).

mod compose;
mod pictures;
#[cfg(stills)]
mod sheets;
#[cfg(not(stills))]
mod surfaces;

use aratu_scene::Rgba;

// As wide as a line on a phone's display.
const MAX_PAGE_WIDTH: u32 = 1280;
const LEAST_PAGE: [u32; 2] = [512, 62];
// Keeps filtering from mixing a run with its neighbors.
const MARGIN: u32 = 1;
const GUTTER: u32 = 1;
pub(crate) const MAX_RUN_WIDTH: u32 = MAX_PAGE_WIDTH - 2 * MARGIN;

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

fn padded_texels([width, height]: [u32; 2]) -> u64 {
    u64::from(width + GUTTER) * u64::from(height + GUTTER)
}

#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct NewText {
    texels: u64,
    widest: u32,
}

impl NewText {
    pub(crate) fn add_run(&mut self, size: [u32; 2]) {
        self.texels += padded_texels(size);
        self.widest = self.widest.max(size[0]);
    }

    pub(crate) fn remove_run(&mut self, size: [u32; 2]) {
        self.texels = self.texels.saturating_sub(padded_texels(size));
    }

    pub(crate) fn add(&mut self, other: Self) {
        self.texels += other.texels;
        self.widest = self.widest.max(other.widest);
    }

    fn page_width(&self) -> u32 {
        let column = self.widest + GUTTER;
        let [across, down] = LEAST_PAGE;
        let filled = self.texels.div_ceil(u64::from(column * down)) as u32;
        let columns = filled.max(across.div_ceil(column));
        let most = (MAX_PAGE_WIDTH - 2 * MARGIN) / column;
        column * columns.min(most).max(1) + 2 * MARGIN
    }
}
