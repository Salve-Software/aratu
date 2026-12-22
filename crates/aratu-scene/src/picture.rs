use bytemuck::{Pod, Zeroable};

use crate::quad::Rounding;
use crate::{Corners, Store};

/// The image a picture shows, the part of it in texels, and its rounded corners.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct ImageStyle {
    pub source: [u16; 4],
    pub image: u32,
    rounding: Rounding,
}

impl ImageStyle {
    pub const fn new(image: u32, source: [u16; 4]) -> Self {
        Self {
            source,
            image,
            rounding: Rounding::NONE,
        }
    }

    pub const fn radius(self, radius: f32) -> Self {
        Self {
            rounding: self.rounding.radius(radius),
            ..self
        }
    }

    /// Rounds only these corners.
    pub const fn corners(self, corners: Corners) -> Self {
        Self {
            rounding: self.rounding.corners(corners),
            ..self
        }
    }

    pub fn corner_radius(&self) -> f32 {
        self.rounding.corner_radius()
    }

    pub fn rounded(&self) -> Corners {
        self.rounding.rounded()
    }
}

/// Consecutive pictures of the same image, drawn in one call.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct PictureRun {
    pub first: usize,
    pub count: usize,
    pub image: u32,
}

impl Store<ImageStyle> {
    /// Collects the runs in slot order, without the empty slots.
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
