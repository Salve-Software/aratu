//! The canvas that the frames of an image are drawn on, one over the other.

use aratu_scene::Image;

use crate::LARGEST;
use crate::png_file::part_of;
use crate::resize::{Texel, shrink};

const MOST_TEXELS: usize = (LARGEST as usize) * (LARGEST as usize);
const CLEAR: Texel = [0; 4];

// What a frame leaves for the next one.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Leaves {
    Itself,
    Nothing,
    WhatWasThere,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct Place {
    pub(super) corner: [u32; 2],
    pub(super) size: [u32; 2],
    pub(super) covers: bool,
    pub(super) leaves: Leaves,
}

pub(super) struct Canvas {
    size: [u32; 2],
    texels: Vec<Texel>,
    last: Option<(Place, Vec<Texel>)>,
}

fn drawn_over(under: Texel, over: Texel) -> Texel {
    let clear = 255 - over[3];
    std::array::from_fn(|channel| over[channel] + part_of(under[channel], clear))
}

impl Canvas {
    pub(super) fn new(size: [u32; 2]) -> Option<Self> {
        let texels = (size[0] as usize).checked_mul(size[1] as usize)?;
        (1..=MOST_TEXELS).contains(&texels).then(|| Self {
            size,
            texels: vec![CLEAR; texels],
            last: None,
        })
    }

    pub(super) fn size(&self) -> [u32; 2] {
        self.size
    }

    pub(super) fn clear(&mut self) {
        self.texels.fill(CLEAR);
        self.last = None;
    }

    // Without what is past the sides of the canvas.
    fn rows_in(&mut self, place: Place) -> impl Iterator<Item = &mut [Texel]> {
        let across = self.size[0] as usize;
        let [left, top] = place.corner.map(|side| side as usize);
        let [width, height] = place.size.map(|side| side as usize);
        let right = left.saturating_add(width).min(across);
        let rows = self.texels.chunks_exact_mut(across);
        let rows = rows.skip(top).take(height);
        rows.map(move |row| &mut row[left.min(right)..right])
    }

    fn undo_the_last(&mut self) {
        let Some((place, before)) = self.last.take() else {
            return;
        };
        match place.leaves {
            Leaves::Itself => {}
            Leaves::Nothing => self.rows_in(place).for_each(|row| row.fill(CLEAR)),
            Leaves::WhatWasThere => {
                let mut before = before.into_iter();
                let texels = self.rows_in(place).flatten();
                texels.for_each(|texel| *texel = before.next().unwrap_or(CLEAR));
            }
        }
    }

    pub(super) fn draw(&mut self, place: Place, still: &Image) {
        self.undo_the_last();
        let before = match place.leaves {
            Leaves::WhatWasThere => self.rows_in(place).flatten().map(|texel| *texel).collect(),
            Leaves::Itself | Leaves::Nothing => Vec::new(),
        };
        let pixels = still.pixels();
        let rows = pixels.as_chunks().0.chunks_exact(still.width() as usize);
        for (row, drawn) in self.rows_in(place).zip(rows) {
            for (under, over) in row.iter_mut().zip(drawn) {
                *under = if place.covers {
                    *over
                } else {
                    drawn_over(*under, *over)
                };
            }
        }
        self.last = Some((place, before));
    }

    pub(super) fn image(&self, [width, height]: [u32; 2]) -> Option<Image> {
        let rgba = self.texels.as_flattened();
        let pixels = if self.size == [width, height] {
            rgba.to_vec()
        } else {
            shrink(rgba, self.size[0], self.size[1], width, height)
        };
        Image::new(width, height, pixels)
    }
}
