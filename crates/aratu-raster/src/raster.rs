//! A scene as the last message left it, and the drawing of it.

use std::time::Instant;

use aratu_render::{BoxPlan, ChangeTracker, SceneChanges, Viewport};
use aratu_scene::{
    GlyphStyle, Image, ImageStyle, NativeViewFrame, Placement, QuadStyle, Rect, Rgba, Scene, Track,
};

use crate::canvas::{Area, Surface};
use crate::columns::Columns;
use crate::part::Part;
use crate::shadows::ShadowMasks;
use crate::textures::Atlas;

/// Draws a scene with the processor, from its changes.
#[derive(Default)]
pub struct Raster {
    layers: Vec<LayerContent>,
    order: Vec<u32>,
    pub(crate) atlas: Atlas,
    pub(crate) images: Vec<Option<Image>>,
    viewport: Option<Viewport>,
    pub(crate) holes: Vec<u32>,
    pub(crate) masks: ShadowMasks,
    tracker: ChangeTracker,
}

#[derive(Default)]
pub(crate) struct LayerContent {
    pub(crate) boxes: Columns<QuadStyle>,
    pub(crate) plan: BoxPlan,
    pub(crate) pictures: Columns<ImageStyle>,
    pub(crate) glyphs: Columns<GlyphStyle>,
    pub(crate) native_view: Option<NativeViewFrame>,
    pub(crate) place: Placement,
    track: Option<Track>,
}

impl LayerContent {
    pub(crate) fn is_empty(&self) -> bool {
        self.boxes.is_empty() && self.pictures.is_empty() && self.glyphs.is_empty()
    }

    pub(crate) fn has_many(&self) -> bool {
        self.boxes.rects.len() + self.pictures.rects.len() + self.glyphs.rects.len() > 1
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
            (layer.pictures).apply(
                &change.pictures,
                |rect, _| painted_by_texture(rect),
                &mut changed,
            );
            (layer.glyphs).apply(
                &change.glyphs,
                |rect, _| painted_by_texture(rect),
                &mut changed,
            );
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
                let shown = of_image.filter_map(|(rect, _)| painted_by_texture(*rect));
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

    /// Moves the layers on a track to where they are at a time.
    pub fn advance_tracks(&mut self, now: Instant) {
        for layer in &mut self.layers {
            let Some(track) = &layer.track else { continue };
            layer.place = track.at(now);
            if now >= track.end() {
                layer.track = None;
            }
        }
    }

    /// Returns the layers in paint order, each with its place in the window.
    pub fn layers(&self) -> impl Iterator<Item = (u32, Placement)> {
        self.order
            .iter()
            .map(|index| (*index, self.layer(*index).place))
    }

    pub(crate) fn layer(&self, index: u32) -> &LayerContent {
        &self.layers[index as usize]
    }

    /// Returns the viewport of the last message.
    pub fn viewport(&self) -> Option<Viewport> {
        self.viewport
    }

    // Before the first message nothing is drawn, so any scale will do.
    pub(crate) fn scale(&self) -> f32 {
        self.viewport.map_or(1.0, |viewport| viewport.scale)
    }

    /// Draws the whole scene over a color.
    pub fn draw(&mut self, surface: &mut impl Surface, clear: Rgba) {
        self.advance_tracks(Instant::now());
        let layers: Vec<(u32, Placement)> = self.layers().collect();
        let (width, height) = surface.size();
        let part = Part {
            layers: &layers,
            clear,
            corner: [0, 0],
            area: Area::new([0, 0], [width, height]),
        };
        self.draw_part(surface, &part);
    }
}

pub(crate) fn painted_by_texture(rect: Rect) -> Option<Rect> {
    (rect.w > 0.0 && rect.h > 0.0).then_some(rect)
}

// A box with one side is no free slot: the stretch of its layer may give it the other.
pub(crate) fn painted_by_box(rect: Rect, style: &QuadStyle) -> Option<Rect> {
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
