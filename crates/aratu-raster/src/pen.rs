//! Draws one layer after another into a surface.

use std::ops::Range;

use aratu_render::{Columns, LayerMirror, PageBounds, SceneMirror};
use aratu_scene::{ImageStyle, Placement, QuadKind, QuadStyle, Radii, Rect};
use bytemuck::Pod;

use crate::boxes::{self, Look};
use crate::canvas::{Area, Bitmap, Canvas, Surface};
use crate::mapping::Mapping;
use crate::part::{paints_in, reaches_into, sight_through};
use crate::pictures::Picture;
use crate::raster::{LayerPlan, painted_by_box};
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

fn items_in<'a, S: Pod + Default + PartialEq>(
    sight: Rect,
    items: &'a Columns<S>,
    pages: &'a PageBounds,
) -> impl Iterator<Item = (&'a Rect, &'a S)> {
    let pages = pages.in_sight(sight);
    let items = pages.flat_map(|(slots, _)| {
        let rects = &items.rects()[slots.clone()];
        rects.iter().zip(&items.styles()[slots])
    });
    items.filter(move |(rect, _)| paints_in(rect, &sight))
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
        layer: (&LayerMirror, &LayerPlan),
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
        layer: (&LayerMirror, &LayerPlan),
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
        (layer, plan): (&LayerMirror, &LayerPlan),
        place: &Placement,
        clip: &Area,
        from: u32,
    ) {
        let mapping = Mapping::new(place, self.scale, self.corner);
        let sight = sight_through(clip, place, self.scale);
        let clip = self.in_surface(clip);
        plan.boxes.runs(from, sight, place, |_, ahead, slots| {
            let boxes = (&*layer.quads, slots, ahead as usize);
            self.draw_boxes(boxes, (&clip, &sight), mapping);
        });
        for (rect, style) in items_in(sight, &layer.pictures, &plan.pictures) {
            if let Some(image) = self.images.image(style.image()) {
                let texels = (&*image.pixels(), [image.width(), image.height()]);
                if let Some(picture) = Picture::new(*rect, style, mapping, texels) {
                    picture.paint(&mut self.canvas, &clip, mapping);
                }
            }
        }
        for (rect, style) in items_in(sight, &layer.glyphs, &plan.glyphs) {
            textures::paint_glyph(&mut self.canvas, &clip, mapping, *rect, style, self.atlas);
        }
    }

    fn draw_boxes(
        &mut self,
        (quads, slots, ahead): (&Columns<QuadStyle>, Range<u32>, usize),
        (clip, sight): (&Area, &Rect),
        mapping: Mapping,
    ) {
        let (rects, styles, ramps) = (quads.rects(), quads.styles(), self.images.ramps());
        for slot in slots.start as usize..slots.end as usize {
            let (rect, style) = (rects[slot], &styles[slot]);
            if !painted_by_box(rect, style).is_some_and(|it| reaches_into(&it, sight)) {
                continue;
            }
            if let QuadKind::Image { slot } = style.kind() {
                self.draw_image((rect, style.radii()), slot.into(), clip, mapping);
                continue;
            }
            let Some(look) = Look::new(rect, style, mapping, ramps) else {
                continue;
            };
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
