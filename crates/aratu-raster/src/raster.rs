//! A scene as the last message left it, and the drawing of it.

use std::ops::Range;
use std::time::Instant;

use aratu_render::{BoxPlan, ChangeTracker, FrameBackdrop, SceneChanges, Viewport};
use aratu_scene::{
    GlyphStyle, Image, ImageStyle, NativeViewFrame, Placement, QuadStyle, Rect, Rgba, Scene, Track,
};

use crate::blend::{pack, premultiplied};
use crate::boxes::{self, Look};
use crate::canvas::{Area, Canvas, Surface};
use crate::columns::Columns;
use crate::mapping::Mapping;
use crate::shadows::ShadowMasks;
use crate::textures::{self, Atlas, Texels};

/// Draws a scene with the processor, from its changes.
#[derive(Default)]
pub struct Raster {
    layers: Vec<LayerContent>,
    order: Vec<u32>,
    atlas: Atlas,
    images: Vec<Option<Image>>,
    viewport: Option<Viewport>,
    holes: Vec<u32>,
    masks: ShadowMasks,
    tracker: ChangeTracker,
}

#[derive(Default)]
struct LayerContent {
    boxes: Columns<QuadStyle>,
    plan: BoxPlan,
    pictures: Columns<ImageStyle>,
    glyphs: Columns<GlyphStyle>,
    native_view: Option<NativeViewFrame>,
    place: Placement,
    track: Option<Track>,
}

impl LayerContent {
    fn is_empty(&self) -> bool {
        self.boxes.is_empty() && self.pictures.is_empty() && self.glyphs.is_empty()
    }
}

impl Raster {
    /// Takes what changed in a scene on the same thread, and marks it clean.
    pub fn sync(&mut self, scene: &mut Scene, viewport: Viewport) {
        let mut changes = SceneChanges::default();
        self.tracker.collect(scene, viewport, &mut changes);
        self.apply(&mut changes, |_, _| ());
    }

    /// Takes a message. `changed` gets the layers that look different, and where in each of them.
    pub fn apply(&mut self, changes: &mut SceneChanges, mut changed: impl FnMut(usize, Rect)) {
        let Some(viewport) = changes.viewport() else {
            return;
        };
        self.viewport = Some(viewport);
        self.order.clear();
        self.order.extend_from_slice(changes.order());
        for change in changes.layers() {
            if change.index >= self.layers.len() {
                (self.layers).resize_with(change.index + 1, LayerContent::default);
            }
            let layer = &mut self.layers[change.index];
            layer.place = change.place;
            layer.track = change.track.cloned();
            layer.native_view = change.native_view;
            let mut changed = |area| changed(change.index, area);
            (layer.boxes).apply(&change.quads, painted_by_box, &mut changed);
            (layer.pictures).apply(&change.pictures, |rect, _| has_size(rect), &mut changed);
            (layer.glyphs).apply(&change.glyphs, |rect, _| has_size(rect), &mut changed);
            layer.plan.resize(change.quads.slots as usize);
            for update in change.quads.runs() {
                let slots = update.run.slots.clone();
                let (rects, styles) = (
                    &layer.boxes.rects[slots.clone()],
                    &layer.boxes.styles[slots],
                );
                (layer.plan).update_pages(update.run.slots.start, rects, styles, viewport);
            }
        }
        self.update_images(changes, changed);
        if let Some(part) = changes.atlas() {
            self.atlas.update(&part);
        }
        changes.clear();
    }

    fn update_images(&mut self, changes: &SceneChanges, mut changed: impl FnMut(usize, Rect)) {
        for slot in changes.removed_images() {
            if let Some(image) = self.images.get_mut(*slot as usize) {
                *image = None;
            }
        }
        for (slot, image) in changes.images() {
            let at = *slot as usize;
            if at >= self.images.len() {
                self.images.resize(at + 1, None);
            }
            self.images[at] = Some(image.clone());
            for (index, layer) in self.layers.iter().enumerate() {
                let pictures = layer.pictures.rects.iter().zip(&layer.pictures.styles);
                let of_image = pictures.filter(|(_, style)| style.image == *slot);
                let shown = of_image.filter_map(|(rect, _)| has_size(*rect));
                shown.for_each(|rect| changed(index, rect));
            }
        }
    }

    /// Shows or hides the hole for a native view, from the next drawing on.
    pub fn set_hole(&mut self, view: u32, open: bool) {
        self.holes.retain(|hole| *hole != view);
        if open {
            self.holes.push(view);
        }
    }

    fn advance_tracks(&mut self, now: Instant) {
        for layer in &mut self.layers {
            let Some(track) = &layer.track else { continue };
            layer.place = track.at(now);
            if now >= track.end() {
                layer.track = None;
            }
        }
    }

    /// Draws the whole scene over a color.
    pub fn draw(&mut self, surface: &mut impl Surface, clear: Rgba) {
        self.advance_tracks(Instant::now());
        let layers = self.order.iter().map(|index| &self.layers[*index as usize]);
        let start = self.viewport.map(|viewport| {
            let places = layers.map(|layer| (&layer.plan, &layer.place));
            (viewport, FrameBackdrop::find(viewport, clear, places))
        });
        let size = surface.size();
        let whole = Area::of([0, 0, size.0, size.1]);
        let mut canvas = Canvas::new(surface);
        let clear = start.map_or(clear, |(_, start)| start.clear);
        canvas.fill(&whole, pack(premultiplied(clear, 1.0)));
        let Some((viewport, start)) = start else {
            return;
        };
        let mut pen = Pen {
            canvas,
            viewport,
            atlas: self.atlas.texels(),
            images: &self.images,
            masks: &mut self.masks,
        };
        for (at, index) in self.order.iter().enumerate().skip(start.layer) {
            let layer = &self.layers[*index as usize];
            let Some(clip) = pen.clip_of(&layer.place).filter(|_| !layer.is_empty()) else {
                continue;
            };
            pen.draw_layer(layer, &clip, start.slot(at));
            let hole = layer.native_view;
            if let Some(view) = hole.filter(|view| self.holes.contains(&view.number)) {
                pen.cut_hole(layer, &clip, view.slot as usize);
            }
        }
    }
}

fn has_size(rect: Rect) -> Option<Rect> {
    (rect.w > 0.0 && rect.h > 0.0).then_some(rect)
}

// A box without a size may get one from the stretch of its layer.
fn painted_by_box(rect: Rect, style: &QuadStyle) -> Option<Rect> {
    let is_free = rect.w <= 0.0 && rect.h <= 0.0;
    let past = style.shadow_margin();
    let painted = Rect::new(
        rect.x - past,
        rect.y - past,
        rect.w + 2.0 * past,
        rect.h + 2.0 * past,
    );
    (!is_free && !style.is_transparent()).then_some(painted)
}

struct Pen<'a> {
    canvas: Canvas<'a>,
    viewport: Viewport,
    atlas: Texels<'a>,
    images: &'a [Option<Image>],
    masks: &'a mut ShadowMasks,
}

impl Pen<'_> {
    fn clip_of(&self, place: &Placement) -> Option<[u32; 4]> {
        let whole = [0, 0, self.viewport.width, self.viewport.height];
        let clip = (place.clip).map_or(Some(whole), |clip| self.viewport.scissor(clip));
        clip.filter(|_| place.opacity > 0.0)
    }

    fn draw_layer(&mut self, layer: &LayerContent, clip: &[u32; 4], from: u32) {
        let (place, area) = (&layer.place, Area::of(*clip));
        let mapping = Mapping::new(place, self.viewport.scale);
        let sight = self.viewport.visible_rect(*clip, place);
        layer.plan.runs(from, sight, place, |_, ahead, slots| {
            self.draw_boxes(&layer.boxes, &area, mapping, slots, ahead as usize);
        });
        let pictures = layer.pictures.rects.iter().zip(&layer.pictures.styles);
        for (rect, style) in pictures {
            if let Some(Some(image)) = self.images.get(style.image as usize) {
                let image = Texels::of(image);
                textures::paint_picture(&mut self.canvas, &area, mapping, *rect, style, image);
            }
        }
        let glyphs = layer.glyphs.rects.iter().zip(&layer.glyphs.styles);
        for (rect, style) in glyphs {
            textures::paint_glyph(&mut self.canvas, &area, mapping, *rect, style, self.atlas);
        }
    }

    fn draw_boxes(
        &mut self,
        boxes: &Columns<QuadStyle>,
        clip: &Area,
        mapping: Mapping,
        slots: Range<u32>,
        ahead: usize,
    ) {
        for slot in slots.start as usize..slots.end as usize {
            let (rect, style) = (boxes.rects[slot], &boxes.styles[slot]);
            let is_free = rect.w <= 0.0 && rect.h <= 0.0;
            let look = Look::new(rect, style, mapping).filter(|_| !is_free);
            let Some(look) = look else { continue };
            let hidden = if ahead > 0 {
                let (rect, style) = (boxes.rects[slot + ahead], &boxes.styles[slot + ahead]);
                boxes::pixels_hidden_by(rect, style, mapping)
            } else {
                Area::EMPTY
            };
            look.paint(&mut self.canvas, clip, mapping, hidden, self.masks);
        }
    }

    fn cut_hole(&mut self, layer: &LayerContent, clip: &[u32; 4], slot: usize) {
        let mapping = Mapping::new(&layer.place, self.viewport.scale);
        let (rect, style) = (layer.boxes.rects[slot], &layer.boxes.styles[slot]);
        boxes::erase(&mut self.canvas, &Area::of(*clip), mapping, rect, style);
    }
}
