use bytemuck::{Pod, Zeroable};

use crate::radii::Rounding;
use crate::{Radii, Rect, Store, TexelRegion};

const KEEPS_PROPORTIONS: u16 = 1;

const fn number_of(image: u32) -> u16 {
    assert!(image <= u16::MAX as u32, "too many images at once");
    image as u16
}

/// The image a picture shows, the part of it in texels, and its rounded corners.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Pod, Zeroable)]
pub struct ImageStyle {
    pub source: [u16; 4],
    rounding: Rounding,
}

impl ImageStyle {
    /// Shows the image in a slot of the scene, one of its first 65,536.
    pub const fn new(image: u32, source: [u16; 4]) -> Self {
        Self {
            source,
            rounding: Rounding::new(0, number_of(image)),
        }
    }

    pub const fn with_radii(self, radii: Radii) -> Self {
        Self {
            rounding: self.rounding.with_radii(radii),
            ..self
        }
    }

    pub const fn radius(self, radius: f32) -> Self {
        self.with_radii(self.radii().radius(radius))
    }

    /// Cuts the image anew, instead of distorting it, where the layer stretches the picture.
    pub const fn keeps_proportions(self) -> Self {
        let radii = self.radii();
        Self {
            rounding: Rounding::new(KEEPS_PROPORTIONS, self.rounding.number()).with_radii(radii),
            ..self
        }
    }

    /// Shows another image of the same size.
    pub const fn with_image(self, image: u32) -> Self {
        Self {
            rounding: self.rounding.with_number(number_of(image)),
            ..self
        }
    }

    /// Returns the slot of its image.
    pub fn image(&self) -> u32 {
        self.rounding.number().into()
    }

    pub const fn radii(&self) -> Radii {
        self.rounding.radii()
    }

    fn has_proportions_to_keep(&self) -> bool {
        self.rounding.flags() == KEEPS_PROPORTIONS
    }

    /// Returns the part of an image of `size` texels to show in a box that is `drawn` wide and tall
    /// once the layer has stretched it.
    pub fn source_in(&self, drawn: [f32; 2], stretch: [f32; 2], size: [u32; 2]) -> [f32; 4] {
        let source = self.source.map(f32::from);
        if stretch == [0.0, 0.0] || !self.has_proportions_to_keep() {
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

    /// Returns where a region of the image shows in the box of a picture, with the texels that are
    /// blended with it.
    pub fn place_of(&self, region: TexelRegion, rect: Rect) -> Rect {
        if self.has_proportions_to_keep() {
            return rect;
        }
        let [x, y, width, height] = self.source.map(f32::from);
        let side = |start: u32, length: u32, first: f32, count: f32, low: f32, drawn: f32| {
            let texel = drawn / count;
            let edge = |at: f32| low + ((at - first) * texel).clamp(0.0, drawn);
            let start = start as f32;
            (edge(start - 1.0), edge(start + length as f32 + 1.0))
        };
        let (left, right) = side(region.x, region.width, x, width, rect.x, rect.w);
        let (top, bottom) = side(region.y, region.height, y, height, rect.y, rect.h);
        Rect::new(left, top, right - left, bottom - top)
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
                Some(run) if run.image == style.image() => run.count = slot + 1 - run.first,
                _ => runs.push(Self {
                    first: slot,
                    count: 1,
                    image: style.image(),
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_image_shows_as_the_one_before_it() {
        let style = |image| {
            let style = ImageStyle::new(image, [1, 2, 30, 40]);
            style.radius(8.0).keeps_proportions()
        };
        assert_eq!(style(3).with_image(65_535), style(65_535));
    }

    #[test]
    fn a_region_of_an_image_shows_in_a_part_of_its_picture() {
        let rect = Rect::new(100.0, 50.0, 40.0, 20.0);
        let whole = ImageStyle::new(0, [0, 0, 80, 40]);
        let region = TexelRegion::from([20, 10, 8, 6]);
        let shown = whole.place_of(region, rect);
        assert_eq!(shown, Rect::new(109.5, 54.5, 5.0, 4.0));
        let edge = whole.place_of(TexelRegion::from([0, 0, 80, 1]), rect);
        assert_eq!(edge, Rect::new(100.0, 50.0, 40.0, 1.0));

        let cut = ImageStyle::new(0, [40, 0, 40, 40]);
        assert_eq!(cut.place_of(region, rect).w, 0.0);
        assert_eq!(whole.keeps_proportions().place_of(region, rect), rect);
    }
}
