use bytemuck::{Pod, Zeroable};

use crate::quad::Rounding;
use crate::{Corners, Rect, Store};

const KEEPS_PROPORTIONS: u16 = 1 << 8;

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

    /// Cuts the image anew, instead of distorting it, where the layer stretches the picture.
    pub const fn keeps_proportions(self) -> Self {
        Self {
            rounding: self.rounding.with_flag(KEEPS_PROPORTIONS),
            ..self
        }
    }

    /// Returns the part of an image of `size` texels to show in a box that is `drawn` wide and tall
    /// once the layer has stretched it.
    pub fn source_in(&self, drawn: [f32; 2], stretch: [f32; 2], size: [u32; 2]) -> [f32; 4] {
        let source = self.source.map(f32::from);
        if stretch == [0.0, 0.0] || !self.rounding.has_flag(KEEPS_PROPORTIONS) {
            return source;
        }
        let [x, y, width, height] = source;
        let [across, down] = size.map(|side| side as f32);
        let scale = (drawn[0] / across).max(drawn[1] / down);
        let [wide, tall] = drawn.map(|side| side / scale);
        let left = x + (width - wide) / 2.0;
        let top = y + (height - tall) / 2.0;
        [
            left.min(across - wide).max(0.0),
            top.min(down - tall).max(0.0),
            wide,
            tall,
        ]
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

impl PictureRun {
    /// Collects the runs of some slots in their order, without the empty ones.
    pub fn collect(rects: &[Rect], styles: &[ImageStyle], runs: &mut Vec<Self>) {
        runs.clear();
        for (slot, (rect, style)) in rects.iter().zip(styles).enumerate() {
            if rect.w <= 0.0 || rect.h <= 0.0 {
                continue;
            }
            match runs.last_mut() {
                Some(run) if run.image == style.image => run.count = slot + 1 - run.first,
                _ => runs.push(Self {
                    first: slot,
                    count: 1,
                    image: style.image,
                }),
            }
        }
    }
}

impl Store<ImageStyle> {
    /// Collects the runs in slot order, without the empty slots.
    pub fn runs(&self, runs: &mut Vec<PictureRun>) {
        PictureRun::collect(&self.rects, &self.styles, runs);
    }
}
