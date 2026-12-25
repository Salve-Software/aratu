//! Draws one layer after another into a surface.

use std::ops::Range;

use aratu_render::{BoxPlan, Columns, LayerMirror, SceneMirror};
use aratu_scene::{ImageStyle, Placement, QuadKind, QuadStyle, Radii, Rect};

use crate::boxes::{self, Look};
use crate::canvas::{Area, Bitmap, Canvas, Surface};
use crate::mapping::Mapping;
use crate::part::{paints_in, sight_through};
use crate::pictures::Picture;
use crate::raster::painted_by_box;
use crate::shadows::ShadowMasks;
use crate::textures::{self, Texels};

pub(crate) struct Pen<'a> {
    pub(crate) canvas: Canvas<'a>,
    pub(crate) corner: [i32; 2],
    pub(crate) scale: f32,
    pub(crate) atlas: Texels<'a>,
    pub(crate) images: &'a SceneMirror,
    pub(crate) masks: &'a mut ShadowMasks,
}

fn has_many(layer: &LayerMirror) -> bool {
    let quads = layer.quads.rects().len();
    quads + layer.pictures.rects().len() + layer.glyphs.rects().len() > 1
}

impl Pen<'_> {
    // Returns another for a surface that starts at `corner`.
    pub(crate) fn on<'a>(&'a mut self, canvas: Canvas<'a>, corner: [i32; 2]) -> Pen<'a> {
        Pen {
            canvas,
            corner,
            scale: self.scale,
            atlas: self.atlas,
            images: self.images,
            masks: self.masks,
        }
    }

    pub(crate) fn in_surface(&self, area: &Area) -> Area {
        let [left, top] = self.corner;
        area.moved([-left, -top])
    }

    pub(crate) fn draw_layer(
        &mut self,
        layer: (&LayerMirror, &BoxPlan),
        place: &Placement,
        clip: &Area,
        from: u32,
    ) {
        if place.opacity < 1.0 && has_many(layer.0) {
            self.draw_as_one(layer, place, clip, from);
        } else {
            self.draw_each(layer, place, clip, from);
        }
    }

    // What is under something else in a faded layer does not show through it.
    fn draw_as_one(
        &mut self,
        layer: (&LayerMirror, &BoxPlan),
        place: &Placement,
        clip: &Area,
        from: u32,
    ) {
        let [width, height] = clip.size();
        let mut whole = Bitmap::new(width, height);
        let mut pen = self.on(Canvas::new(&mut whole), clip.origin());
        let opaque = Placement {
            opacity: 1.0,
            ..*place
        };
        pen.draw_each(layer, &opaque, clip, from);
        let area = self.in_surface(clip);
        self.canvas.draw(&area, whole.pixels(), place.opacity);
    }

    fn draw_each(
        &mut self,
        (layer, plan): (&LayerMirror, &BoxPlan),
        place: &Placement,
        clip: &Area,
        from: u32,
    ) {
        let mapping = Mapping::new(place, self.scale, self.corner);
        let sight = sight_through(clip, place, self.scale);
        let clip = self.in_surface(clip);
        plan.runs(from, sight, place, |_, ahead, slots| {
            self.draw_boxes(&layer.quads, &clip, mapping, slots, ahead as usize);
        });
        let pictures = layer.pictures.rects().iter().zip(layer.pictures.styles());
        for (rect, style) in pictures.filter(|(rect, _)| paints_in(rect, &sight)) {
            if let Some(image) = self.images.image(style.image()) {
                let texels = (&*image.pixels(), [image.width(), image.height()]);
                if let Some(picture) = Picture::new(*rect, style, mapping, texels) {
                    picture.paint(&mut self.canvas, &clip, mapping);
                }
            }
        }
        let glyphs = layer.glyphs.rects().iter().zip(layer.glyphs.styles());
        for (rect, style) in glyphs.filter(|(rect, _)| paints_in(rect, &sight)) {
            textures::paint_glyph(&mut self.canvas, &clip, mapping, *rect, style, self.atlas);
        }
    }

    fn draw_boxes(
        &mut self,
        quads: &Columns<QuadStyle>,
        clip: &Area,
        mapping: Mapping,
        slots: Range<u32>,
        ahead: usize,
    ) {
        let (rects, styles, ramps) = (quads.rects(), quads.styles(), self.images.ramps());
        for slot in slots.start as usize..slots.end as usize {
            let (rect, style) = (rects[slot], &styles[slot]);
            if let QuadKind::Image { slot } = style.kind() {
                self.draw_image((rect, style.radii()), slot.into(), clip, mapping);
                continue;
            }
            let look =
                painted_by_box(rect, style).and_then(|_| Look::new(rect, style, mapping, ramps));
            let Some(look) = look else { continue };
            let hidden = if ahead > 0 {
                boxes::pixels_hidden_by(rects[slot + ahead], &styles[slot + ahead], mapping)
            } else {
                Area::EMPTY
            };
            look.paint(&mut self.canvas, clip, mapping, hidden, self.masks);
        }
    }

    fn draw_image(
        &mut self,
        (rect, radii): (Rect, Radii),
        slot: u32,
        clip: &Area,
        mapping: Mapping,
    ) {
        let Some(image) = self.images.image(slot) else {
            return;
        };
        let size = [image.width(), image.height()];
        let whole = [0, 0, size[0] as u16, size[1] as u16];
        let style = ImageStyle::new(slot, whole).with_radii(radii);
        if let Some(picture) = Picture::new(rect, &style, mapping, (&*image.pixels(), size)) {
            picture.paint(&mut self.canvas, clip, mapping);
        }
    }

    pub(crate) fn cut_hole(
        &mut self,
        quads: &Columns<QuadStyle>,
        place: &Placement,
        clip: &Area,
        slot: usize,
    ) {
        let mapping = Mapping::new(place, self.scale, self.corner);
        let (rect, style) = (quads.rects()[slot], &quads.styles()[slot]);
        let clip = self.in_surface(clip);
        boxes::erase(&mut self.canvas, &clip, mapping, rect, style);
    }
}
