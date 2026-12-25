//! Layers that are seen as much as the shape of their mask is opaque. They are drawn over what is
//! there, which then comes back where the shape is clear.

use aratu_scene::{LayerId, MaskPart, Placement};

use crate::blend::mixed;
use crate::canvas::{Area, Bitmap, Canvas, Surface};
use crate::part::Content;
use crate::pen::Pen;
use crate::raster::Raster;

type Member = (u32, Placement);

const OPAQUE: u32 = 255;

impl Raster {
    fn mask_of(&self, (index, _): &Member, outer: Option<MaskPart>) -> Option<LayerId> {
        let part = self.scene.mask_inside(*index, outer);
        part.map(|part| part.base)
    }

    // Draws layers of one side of the mask `outer`, the first from a slot on.
    pub(crate) fn draw_layers(
        &self,
        pen: &mut Pen<'_>,
        layers: &[Member],
        outer: Option<MaskPart>,
        area: &Area,
        first_slot: u32,
    ) {
        let mask_of = |layer: &Member| self.mask_of(layer, outer);
        let mut from = first_slot;
        for run in layers.chunk_by(|one, other| mask_of(one) == mask_of(other)) {
            if let Some(base) = mask_of(&run[0]) {
                self.draw_masked(pen, run, (base, outer), area);
                continue;
            }
            for layer in run {
                self.draw_layer(pen, layer, area, std::mem::take(&mut from));
            }
        }
    }

    fn draw_masked(
        &self,
        pen: &mut Pen<'_>,
        layers: &[Member],
        (base, outer): (LayerId, Option<MaskPart>),
        area: &Area,
    ) {
        let is_shape = |(index, _): &Member| {
            let part = self.scene.mask_inside(*index, outer);
            part.is_some_and(|part| part.is_shape)
        };
        let (shape, content): (Vec<Member>, Vec<Member>) =
            layers.iter().copied().partition(is_shape);
        let part = |is_shape: bool| Some(MaskPart { base, is_shape });
        let drawn = content
            .iter()
            .filter_map(|(index, place)| self.area_to_draw((*index, place), area));
        let drawn = drawn.fold(Area::EMPTY, |all, one| all.around(&one));
        let (seen, opacity) = match self.content_inside(&shape, part(true), &drawn) {
            Content::Nothing => return,
            Content::Plain { area, color } => (area, Some(u32::from(color.0[3]))),
            Content::Painted { area, .. } => (area, None),
        };
        if opacity == Some(OPAQUE) {
            return self.draw_layers(pen, &content, part(false), &seen, 0);
        }
        let before = pen.pixels_in(&seen);
        self.draw_layers(pen, &content, part(false), &seen, 0);
        if let Some(opacity) = opacity {
            let coverage = std::iter::repeat(opacity);
            return pen.bring_back(&seen, &before, coverage);
        }
        let [width, height] = seen.size();
        let mut coverage = Bitmap::new(width, height);
        let mut apart = pen.on(Canvas::new(&mut coverage), seen.origin());
        self.draw_layers(&mut apart, &shape, part(true), &seen, 0);
        let coverage = coverage.pixels().iter().map(|pixel| pixel >> 24);
        pen.bring_back(&seen, &before, coverage);
    }
}

impl Pen<'_> {
    fn pixels_in(&mut self, area: &Area) -> Vec<u32> {
        let there = self.in_surface(area);
        let mut pixels = Vec::with_capacity(there.across.len() * there.down.len());
        for y in there.down.clone() {
            pixels.extend_from_slice(self.canvas.row(y, &there.across));
        }
        pixels
    }

    fn bring_back(&mut self, area: &Area, before: &[u32], mut coverage: impl Iterator<Item = u32>) {
        let there = self.in_surface(area);
        let rows = before.chunks_exact(there.across.len());
        for (y, before) in there.down.clone().zip(rows) {
            let drawn = self.canvas.row(y, &there.across).iter_mut();
            for ((pixel, before), covered) in drawn.zip(before).zip(&mut coverage) {
                *pixel = mixed(*before, *pixel, covered);
            }
        }
    }
}
