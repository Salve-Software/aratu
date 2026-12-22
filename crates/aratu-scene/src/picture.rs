//! Pictures, by the image they show a part of.

use bytemuck::{Pod, Zeroable};

use crate::quad::Round;
use crate::{Corners, Store};

/// The image an instance shows by its slot, the part of it in texels, and the corners rounded.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct ImageStyle {
    pub source: [u16; 4],
    pub image: u32,
    round: Round,
}

impl ImageStyle {
    pub const fn new(image: u32, source: [u16; 4]) -> Self {
        Self {
            source,
            image,
            round: Round::NONE,
        }
    }

    pub const fn radius(self, radius: f32) -> Self {
        Self {
            round: self.round.radius(radius),
            ..self
        }
    }

    /// Rounds only `corners` by the radius, and leaves the others square.
    pub const fn corners(self, corners: Corners) -> Self {
        Self {
            round: self.round.corners(corners),
            ..self
        }
    }

    /// The radius of the corners it rounds, which half of the smaller side limits.
    pub fn corner_radius(&self) -> f32 {
        self.round.corner_radius()
    }

    pub fn rounded(&self) -> Corners {
        self.round.rounded()
    }
}

/// Consecutive picture slots that show the same image: what one draw call can draw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureRun {
    pub first: usize,
    pub count: usize,
    pub image: u32,
}

impl Store<ImageStyle> {
    /// The runs of pictures in slot order, leaving out free and empty slots.
    pub fn runs(&self, runs: &mut Vec<PictureRun>) {
        runs.clear();
        for (slot, (rect, style)) in self.rects.iter().zip(&self.styles).enumerate() {
            if rect.w <= 0.0 || rect.h <= 0.0 {
                continue;
            }
            match runs.last_mut() {
                Some(run) if run.image == style.image => run.count = slot + 1 - run.first,
                _ => runs.push(PictureRun {
                    first: slot,
                    count: 1,
                    image: style.image,
                }),
            }
        }
    }
}
