//! Layers that are seen as much as the shape of their mask is opaque. They are drawn over what is
//! there, which then comes back where the shape is clear.

use std::ops::Range;

use aratu_scene::{LayerId, MaskPart, Placement};

use crate::blend::{mixed, scaled};
use crate::canvas::{Area, Bitmap, Canvas, Surface};
use crate::glance::Question;
use crate::part::{Content, Part};
use crate::pen::Pen;
use crate::raster::Raster;

type Member = (u32, Placement);

const OPAQUE: u32 = 255;
const SMALLEST_SHARE_TO_SPLIT: u64 = 4;

enum Coverage {
    SameAllOver(u32),
    OfEachPixel(Vec<u32>),
}

impl Raster {
    pub(crate) fn draw_layers(
        &self,
        pen: &mut Pen<'_>,
        layers: &[Member],
        outer: Option<MaskPart>,
        area: &Area,
        first_slot: u32,
    ) {
        let mask_of = |(index, _): &Member| {
            let part = self.scene.mask_inside(*index, outer);
            part.map(|part| part.base)
        };
        let mut from = first_slot;
        for run in layers.chunk_by(|one, other| mask_of(one) == mask_of(other)) {
            let Some(base) = mask_of(&run[0]) else {
                for layer in run {
                    self.draw_layer(pen, layer, area, std::mem::take(&mut from));
                }
                continue;
            };
            let (shape, content) = self.sides_of(run, base, outer);
            if shape.is_empty() {
                let is_shape = false;
                let inside = Some(MaskPart { base, is_shape });
                self.draw_layers(pen, &content, inside, area, std::mem::take(&mut from));
            } else {
                self.draw_masked(pen, [&shape, &content], base, area);
            }
        }
    }

    fn sides_of(
        &self,
        layers: &[Member],
        base: LayerId,
        outer: Option<MaskPart>,
    ) -> (Vec<Member>, Vec<Member>) {
        let shape = Some(MaskPart {
            base,
            is_shape: true,
        });
        let is_shape = |(index, _): &Member| self.scene.mask_inside(*index, outer) == shape;
        layers.iter().copied().partition(is_shape)
    }

    fn draw_masked(
        &self,
        pen: &mut Pen<'_>,
        [shape, content]: [&[Member]; 2],
        base: LayerId,
        area: &Area,
    ) {
        let part = |is_shape: bool| Some(MaskPart { base, is_shape });
        let drawn = content
            .iter()
            .filter_map(|(index, place)| self.area_to_draw((*index, place), area));
        let drawn = drawn.fold(Area::EMPTY, |all, one| all.around(&one));
        let of_shape = self.glance(shape, part(true), &drawn, Question::WhatIsHidden);
        let (seen, whole) = (of_shape.painted, of_shape.hidden);
        if seen.is_empty() {
            return;
        }
        if whole.pixels() * SMALLEST_SHARE_TO_SPLIT >= seen.pixels() {
            self.draw_layers(pen, content, part(false), &whole, 0);
            let strips = seen.outside(&whole);
            let strips = strips.iter().filter(|strip| !strip.is_empty());
            return strips.for_each(|strip| self.draw_masked(pen, [shape, content], base, strip));
        }
        let before = pen.pixels_in(&seen);
        self.draw_layers(pen, content, part(false), &seen, 0);
        match self.coverage_of(pen, shape, base, &seen) {
            Coverage::SameAllOver(opacity) => pen.each_row_in(&seen, |at, row| {
                for (pixel, before) in row.iter_mut().zip(&before[at]) {
                    *pixel = mixed(*before, *pixel, opacity);
                }
            }),
            Coverage::OfEachPixel(coverage) => pen.each_row_in(&seen, |at, row| {
                let there = before[at.clone()].iter().zip(&coverage[at]);
                for (pixel, (before, covered)) in row.iter_mut().zip(there) {
                    *pixel = mixed(*before, *pixel, *covered);
                }
            }),
        }
    }

    fn coverage_of(
        &self,
        pen: &mut Pen<'_>,
        shape: &[Member],
        base: LayerId,
        area: &Area,
    ) -> Coverage {
        let is_shape = true;
        let inside = Some(MaskPart { base, is_shape });
        match self.content_inside(shape, inside, area) {
            Content::Nothing => Coverage::SameAllOver(0),
            Content::Plain { area: all, color } if all == *area => {
                Coverage::SameAllOver(u32::from(color.0[3]))
            }
            _ => {
                let [width, height] = area.size();
                let mut coverage = Bitmap::new(width, height);
                let mut apart = pen.on(Canvas::new(&mut coverage), area.origin());
                self.draw_layers(&mut apart, shape, inside, area, 0);
                Coverage::OfEachPixel(coverage.pixels().iter().map(|pixel| pixel >> 24).collect())
            }
        }
    }

    pub(crate) fn draw_over_mask(&self, pen: &mut Pen<'_>, part: &Part<'_>, base: LayerId) {
        let (shape, behind) = self.sides_of(part.layers, base, None);
        let ground = Part {
            layers: &behind,
            over: None,
            area: part.area.clone(),
            ..*part
        };
        self.draw_part_with(pen, &ground);
        match self.coverage_of(pen, &shape, base, &part.area) {
            Coverage::SameAllOver(opacity) => pen.each_row_in(&part.area, |_, row| {
                for pixel in row {
                    *pixel = scaled(*pixel, OPAQUE - opacity);
                }
            }),
            Coverage::OfEachPixel(coverage) => pen.each_row_in(&part.area, |at, row| {
                for (pixel, covered) in row.iter_mut().zip(&coverage[at]) {
                    *pixel = scaled(*pixel, OPAQUE - covered);
                }
            }),
        }
    }

    /// Returns the largest box of the shape of a mask that is opaque, of those in an area.
    pub fn opaque_part_of_mask(&self, base: LayerId, layers: &[Member], area: &Area) -> Area {
        let (shape, _) = self.sides_of(layers, base, None);
        let is_shape = true;
        let inside = Some(MaskPart { base, is_shape });
        self.glance(&shape, inside, area, Question::WhatIsHidden)
            .hidden
    }

    pub(crate) fn shapes_among(&self, layers: &[Member], outer: Option<MaskPart>) -> Vec<LayerId> {
        let mut shapes = Vec::new();
        if !self.scene.has_masks() {
            return shapes;
        }
        for (index, _) in layers {
            let mut part = self.scene.mask_inside(*index, outer);
            while let Some(own) = part {
                if own.is_shape && !shapes.contains(&own.base) {
                    shapes.push(own.base);
                }
                part = self.scene.mask_inside(*index, part);
            }
        }
        shapes
    }

    // The part of a layer in the outermost mask inside of `outer` that has one of these shapes.
    pub(crate) fn cut_inside(
        &self,
        index: u32,
        outer: Option<MaskPart>,
        shapes: &[LayerId],
    ) -> Option<MaskPart> {
        let mut part = self.scene.mask_inside(index, outer);
        while part.is_some_and(|own| !shapes.contains(&own.base)) {
            part = self.scene.mask_inside(index, part);
        }
        part
    }
}

impl Pen<'_> {
    fn pixels_in(&mut self, area: &Area) -> Vec<u32> {
        let mut pixels = Vec::with_capacity(area.pixels() as usize);
        self.each_row_in(area, |_, row| pixels.extend_from_slice(row));
        pixels
    }

    // `act` also gets which of all of the pixels of the area the ones of a row are.
    fn each_row_in(&mut self, area: &Area, mut act: impl FnMut(Range<usize>, &mut [u32])) {
        let there = self.in_surface(area);
        let mut at = 0;
        for y in there.down.clone() {
            let row = self.canvas.row(y, &there.across);
            act(at..at + row.len(), row);
            at += row.len();
        }
    }
}
