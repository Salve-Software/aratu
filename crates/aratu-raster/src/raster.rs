//! A scene as the last message left it, and the drawing of it.

use std::sync::Arc;
use std::time::Instant;

use aratu_render::{
    BoxPlan, ChangeTracker, LayerChange, LayerMirror, PageBounds, SceneChanges, SceneMirror,
    Viewport,
};
use aratu_scene::{Placement, QuadStyle, Rect, Rgba, Scene};

use crate::canvas::{Area, Surface};
use crate::changed::changed_parts;
use crate::part::Part;
use crate::shadows::ShadowMasks;

/// Draws a scene with the processor, from its changes.
#[derive(Default)]
pub struct Raster {
    pub(crate) scene: SceneMirror,
    pub(crate) plans: Vec<Arc<LayerPlan>>,
    pub(crate) holes: Vec<u32>,
    pub(crate) masks: Vec<ShadowMasks>,
    tracker: ChangeTracker,
}

// Where the items of a layer are, for most of them to be passed over.
#[derive(Clone, Default)]
pub(crate) struct LayerPlan {
    pub(crate) boxes: BoxPlan,
    pub(crate) pictures: PageBounds,
    pub(crate) glyphs: PageBounds,
}

impl LayerPlan {
    fn is_changed_by(&self, change: &LayerChange<'_>) -> bool {
        !change.quads.is_nothing(self.boxes.slots())
            || !change.pictures.is_nothing(self.pictures.slots())
            || !change.glyphs.is_nothing(self.glyphs.slots())
    }

    fn follow(&mut self, change: &LayerChange<'_>, layer: &LayerMirror, viewport: Viewport) {
        let quads = &layer.quads;
        self.boxes.resize(quads.rects().len());
        for update in change.quads.runs() {
            let slots = update.run.slots.clone();
            let (rects, styles) = (&quads.rects()[slots.clone()], &quads.styles()[slots]);
            (self.boxes).update_pages(update.run.slots.start, rects, styles, viewport);
        }
        (self.pictures).follow(&change.pictures, layer.pictures.rects());
        self.glyphs.follow(&change.glyphs, layer.glyphs.rects());
    }

    pub(crate) fn bounds(&self) -> Option<Rect> {
        let all = [self.boxes.bounds(), self.pictures.all(), self.glyphs.all()];
        all.into_iter().flatten().reduce(Rect::union)
    }
}

pub(crate) fn is_empty(layer: &LayerMirror) -> bool {
    layer.quads.is_empty() && layer.pictures.is_empty() && layer.glyphs.is_empty()
}

impl Raster {
    /// Returns another that draws the scene as it is now, for another thread. Both share what is in
    /// the layers until it changes in one of them.
    pub fn snapshot(&self) -> Self {
        Self {
            scene: self.scene.clone(),
            plans: self.plans.clone(),
            holes: self.holes.clone(),
            masks: self.masks.first().cloned().into_iter().collect(),
            tracker: ChangeTracker::default(),
        }
    }

    /// Takes what changed in a scene on the same thread, and marks it clean.
    pub fn sync(&mut self, scene: &mut Scene, viewport: Viewport) {
        self.sync_at(scene, viewport, Instant::now());
    }

    /// Like `sync`, at a time of a clock of its own, by which the scene has its tracks.
    pub fn sync_at(&mut self, scene: &mut Scene, viewport: Viewport, now: Instant) {
        let mut message = SceneChanges::default();
        self.tracker.collect(scene, viewport, now, &mut message);
        self.apply(&message, |_, _| ());
    }

    /// Takes a message. `changed` gets the layers that look different, and where in each of them.
    pub fn apply(&mut self, message: &SceneChanges, mut changed: impl FnMut(usize, Rect)) {
        self.scene.apply(message, |layer, change| {
            let parts = changed_parts(change).into_iter().flatten();
            parts.for_each(|part| changed(layer, part));
        });
        let Some(viewport) = message.viewport() else {
            return;
        };
        for change in message.layers() {
            if change.index >= self.plans.len() {
                self.plans.resize_with(change.index + 1, Arc::default);
            }
            let plan = &mut self.plans[change.index];
            if plan.is_changed_by(&change) {
                let layer = self.scene.layer(change.index as u32);
                Arc::make_mut(plan).follow(&change, layer, viewport);
            }
        }
    }

    /// Returns the scene as the last message left it.
    pub fn scene(&self) -> &SceneMirror {
        &self.scene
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
        for layer in self.scene.layers_mut() {
            let Some(track) = &layer.track else { continue };
            layer.place = track.at(now);
            if track.is_over(now) {
                layer.track = None;
            }
        }
    }

    /// Returns the layers in paint order, each with its place in the window.
    pub fn layers(&self) -> impl Iterator<Item = (u32, Placement)> {
        let place = |index: &u32| (*index, self.scene.layer(*index).place);
        self.scene.order().iter().map(place)
    }

    /// Returns the pixels to a point, or 1 before the first message.
    pub fn scale(&self) -> f32 {
        (self.scene.viewport()).map_or(1.0, |viewport| viewport.scale)
    }

    /// Draws the whole scene over a color.
    pub fn draw(&mut self, surface: &mut impl Surface, clear: Rgba) {
        self.draw_at(surface, clear, Instant::now());
    }

    /// Like `draw`, with what is on a track where that has it at a time.
    pub fn draw_at(&mut self, surface: &mut impl Surface, clear: Rgba, now: Instant) {
        self.advance_tracks(now);
        let layers: Vec<(u32, Placement)> = self.layers().collect();
        let (width, height) = surface.size();
        let part = Part {
            layers: &layers,
            clear,
            over: None,
            corner: [0, 0],
            area: Area::new([0, 0], [width, height]),
        };
        self.draw_parts([(surface, &part)]);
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
