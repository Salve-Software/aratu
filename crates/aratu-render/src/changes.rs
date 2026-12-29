//! The changes of a scene, collected into a message for a renderer on another thread.

mod whole;

use std::marker::PhantomData;
use std::ops::Range;
use std::time::Instant;

use aratu_scene::{
    Atlas, AtlasTexels, GlyphStyle, Image, ImageStyle, Images, Layer, LazyStore, Masking,
    NativeViewFrame, PictureRun, Placement, QuadStyle, Rect, Scene, ScrollView, SlotRun, Store,
    TexelRegion, Track,
};
use bytemuck::Pod;

use crate::{SyncStats, Viewport};

type Cell = [u32; 4];

const MIN_CAPACITY: u32 = 16;
const MAX_KEPT_BYTES: usize = 64 << 10;
const MOST_BOXES_OF_A_SHAPE: usize = 256;

/// Remembers what a renderer already received from a scene.
#[derive(Default)]
pub struct ChangeTracker {
    layers: Vec<TrackedLayer>,
    images: Vec<Option<u32>>,
    removals: u64,
    atlas: Option<((u32, u32), u32)>,
    runs: Vec<PictureRun>,
}

#[derive(Clone, Copy, Default)]
struct TrackedLayer {
    rooms: [u32; 3],
    is_pending: bool,
}

/// The changes of a scene since the last message; a frame is drawn from it without the scene.
#[derive(Default)]
pub struct SceneChanges {
    viewport: Option<Viewport>,
    order: Vec<u32>,
    scroll_views: Vec<Option<ScrollView>>,
    masks: Vec<Masking>,
    opaque_shapes: Vec<(u32, Rect)>,
    layers: Vec<LayerPart>,
    runs: Vec<RunPart>,
    cells: Vec<Cell>,
    shown: Vec<PictureRun>,
    gone: Vec<u32>,
    images: Vec<(u32, Image)>,
    patches: Vec<ImagePatch>,
    texels: Vec<u8>,
    ramps: Option<u32>,
    atlas: Option<AtlasPart>,
}

struct ImagePatch {
    slot: u32,
    region: TexelRegion,
    texels: Range<usize>,
}

struct LayerPart {
    index: usize,
    place: Placement,
    track: Option<Track>,
    stores: [StorePart; 3],
    native_view: Option<NativeViewFrame>,
    shown: Option<Range<usize>>,
}

struct StorePart {
    slots: u32,
    room: Option<u32>,
    runs: Range<usize>,
}

struct RunPart {
    run: SlotRun,
    rects: Option<usize>,
    styles: Option<usize>,
}

struct AtlasPart {
    size: (u32, u32),
    fresh: bool,
    region: TexelRegion,
    texels: AtlasTexels,
}

/// The new placement of a layer and the changes of its stores.
pub struct LayerChange<'a> {
    pub index: usize,
    pub place: Placement,
    pub track: Option<&'a Track>,
    pub quads: StoreChange<'a, QuadStyle>,
    pub pictures: StoreChange<'a, ImageStyle>,
    pub glyphs: StoreChange<'a, GlyphStyle>,
    pub native_view: Option<NativeViewFrame>,
    pub shown: Option<&'a [PictureRun]>,
}

/// The number of slots of a store, and its new capacity when it outgrew the last one.
pub struct StoreChange<'a, S> {
    pub slots: u32,
    pub room: Option<u32>,
    runs: &'a [RunPart],
    cells: &'a [Cell],
    style: PhantomData<S>,
}

/// A run of changed slots. The column that did not change is empty, except for quads.
pub struct RunChange<'a, S> {
    pub run: &'a SlotRun,
    pub rects: &'a [Rect],
    pub styles: &'a [S],
}

/// A changed region of an image that was sent before, in rows.
pub struct ImageChange<'a> {
    pub slot: u32,
    pub region: TexelRegion,
    pub rows: &'a [u8],
}

/// A changed region of the glyph atlas; `fresh` when the atlas was replaced.
pub struct AtlasChange<'a> {
    pub size: (u32, u32),
    pub fresh: bool,
    pub region: TexelRegion,
    pub texels: &'a AtlasTexels,
}

impl ChangeTracker {
    /// Collects the changes into the message, on top of any not yet taken, and marks the scene
    /// clean. A track that ended by `now` is dropped.
    pub fn collect(
        &mut self,
        scene: &mut Scene,
        viewport: Viewport,
        now: Instant,
        changes: &mut SceneChanges,
    ) -> SyncStats {
        let mut stats = SyncStats::default();
        self.restore_uncollected(scene, changes);
        scene.take_reorder();
        changes.viewport = Some(viewport);
        (changes.order).extend(scene.order().iter().map(|id| id.index() as u32));
        (changes.scroll_views).extend(scene.order().iter().map(|id| scene.scroll_view(*id)));
        if scene.has_masks() {
            for id in scene.order() {
                let (masking, quads) = (scene.masking(*id), &scene[*id].quads);
                let boxes = (quads.rects(), quads.styles());
                changes.push_masking(id.index() as u32, masking, boxes);
            }
        }

        changes.ramps = scene.paint_ramps();
        let removed = self.collect_removed_images(&scene.images, changes);
        for (slot, region) in scene.images.take_updates() {
            self.collect_updated_image(&scene.images, (slot, region), changes, &mut stats);
        }
        if let Some(slot) = changes.ramps {
            self.collect_new_image(&scene.images, slot, changes, &mut stats);
        }
        for slot in scene.images.in_quads() {
            self.collect_new_image(&scene.images, *slot, changes, &mut stats);
        }
        let (layers, _, images, _) = scene.split_mut();
        for (index, layer) in layers.iter_mut().enumerate() {
            if index == self.layers.len() {
                self.layers.push(TrackedLayer::default());
                layer.invalidate();
            }
            let tracked = &mut self.layers[index];
            let [quads, pictures, glyphs] = tracked.rooms;
            let is_pending = std::mem::take(&mut tracked.is_pending);
            let listed =
                is_pending || layer.pictures.is_dirty() || is_emptied(pictures, &layer.pictures);
            let is_changed =
                listed || is_emptied(quads, &layer.quads) || is_emptied(glyphs, &layer.glyphs);
            let is_changed = is_changed || layer.is_dirty();
            layer.advance(now);
            let first = changes.shown.len();
            if listed || removed {
                layer.pictures.runs(&mut self.runs);
            }
            if is_changed {
                let part = changes.layer(index, layer, &mut tracked.rooms, &mut stats);
                changes.layers.push(part);
            }
            if listed && let Some(part) = changes.layers.last_mut() {
                changes.shown.extend_from_slice(&self.runs);
                part.shown = Some(first..changes.shown.len());
            }
            if listed || removed {
                for at in 0..self.runs.len() {
                    self.collect_new_image(images, self.runs[at].image, changes, &mut stats);
                }
            }
        }
        self.collect_atlas(&mut scene.atlas, changes, &mut stats);
        stats
    }

    fn restore_uncollected(&mut self, scene: &mut Scene, changes: &mut SceneChanges) {
        for part in changes.layers.drain(..) {
            let (tracked, layer) = (
                &mut self.layers[part.index],
                &mut scene.layers_mut()[part.index],
            );
            tracked.is_pending = true;
            for (room, store) in tracked.rooms.iter_mut().zip(&part.stores) {
                if store.room.is_some() {
                    *room = 0;
                }
            }
            let [quads, pictures, glyphs] =
                (part.stores).map(|store| changes.runs[store.runs].iter().map(|part| &part.run));
            quads.for_each(|run| layer.quads.restore_dirty(run));
            pictures.for_each(|run| layer.pictures.restore_dirty(run));
            glyphs.for_each(|run| layer.glyphs.restore_dirty(run));
        }
        if let Some(part) = changes.atlas.take() {
            scene.atlas.mark(part.region);
            if part.fresh {
                self.atlas = None;
            }
        }
        changes.order.clear();
        changes.scroll_views.clear();
        changes.masks.clear();
        changes.opaque_shapes.clear();
        changes.runs.clear();
        changes.cells.clear();
        changes.shown.clear();
    }

    fn collect_removed_images(&mut self, images: &Images, changes: &mut SceneChanges) -> bool {
        let removals = images.removals();
        if std::mem::replace(&mut self.removals, removals) == removals {
            return false;
        }
        for (slot, sent) in (0..).zip(&mut self.images) {
            let current = images.slot(slot).map(|(generation, _)| generation);
            if sent
                .take_if(|generation| Some(*generation) != current)
                .is_none()
            {
                continue;
            }
            changes.patches.retain(|patch| patch.slot != slot);
            match changes
                .images
                .iter()
                .position(|(sending, _)| *sending == slot)
            {
                Some(at) => drop(changes.images.swap_remove(at)),
                None => changes.gone.push(slot),
            }
        }
        true
    }

    fn collect_updated_image(
        &self,
        images: &Images,
        (slot, region): (u32, TexelRegion),
        changes: &mut SceneChanges,
        stats: &mut SyncStats,
    ) {
        let sent = self.images.get(slot as usize).copied().flatten();
        let Some((generation, image)) = images.slot(slot) else {
            return;
        };
        if sent != Some(generation) {
            return;
        }
        let mut waiting = changes.images.iter_mut();
        if let Some((_, waiting)) = waiting.find(|(waiting, _)| *waiting == slot) {
            *waiting = image.for_renderer();
            return;
        }
        let first = changes.texels.len();
        let Some(rows) = image.rows(region) else {
            changes.images.push((slot, image.for_renderer()));
            return;
        };
        let count = region.width as usize * region.height as usize;
        changes.texels.reserve(4 * count);
        for row in rows {
            changes.texels.extend_from_slice(row);
        }
        let texels = first..changes.texels.len();
        stats.add(texels.len() as u64);
        changes.patches.push(ImagePatch {
            slot,
            region,
            texels,
        });
    }

    fn collect_new_image(
        &mut self,
        images: &Images,
        slot: u32,
        changes: &mut SceneChanges,
        stats: &mut SyncStats,
    ) {
        let Some((generation, image)) = images.slot(slot) else {
            return;
        };
        let at = slot as usize;
        if at >= self.images.len() {
            self.images.resize(at + 1, None);
        }
        if self.images[at].is_none() {
            self.images[at] = Some(generation);
            stats.add(image.byte_len() as u64);
            changes.images.push((slot, image.for_renderer()));
        }
    }

    fn collect_atlas(
        &mut self,
        atlas: &mut Atlas,
        changes: &mut SceneChanges,
        stats: &mut SyncStats,
    ) {
        let (size, generation) = (atlas.size(), atlas.generation());
        let fresh = self.atlas != Some((size, generation));
        if fresh {
            atlas.take_dirty();
            atlas.invalidate();
        }
        let Some(region) = atlas.take_dirty() else {
            return;
        };
        stats.add(u64::from(region.width) * u64::from(region.height));
        self.atlas = Some((size, generation));
        changes.atlas = Some(AtlasPart {
            size,
            fresh,
            region,
            texels: atlas.texels().clone(),
        });
    }
}

fn is_emptied<S: Copy + Default + PartialEq>(room: u32, store: &Store<S>) -> bool {
    room > 0 && store.slots() == 0
}

fn largest_opaque((rects, styles): (&[Rect], &[QuadStyle])) -> Option<Rect> {
    let boxes = rects.iter().zip(styles).take(MOST_BOXES_OF_A_SHAPE);
    let opaque = boxes.filter_map(|(rect, style)| style.opaque_rect(*rect));
    let area = |rect: &Rect| rect.w * rect.h;
    opaque.max_by(|one, other| area(one).total_cmp(&area(other)))
}

fn cleared<T>(mut column: Vec<T>) -> Vec<T> {
    column.clear();
    if column.capacity() * size_of::<T>() > MAX_KEPT_BYTES {
        Vec::new()
    } else {
        column
    }
}

impl SceneChanges {
    fn push_masking(&mut self, layer: u32, masking: Masking, boxes: (&[Rect], &[QuadStyle])) {
        self.masks.push(masking);
        if masking.within.is_some_and(|part| part.is_shape) {
            let opaque = largest_opaque(boxes);
            (self.opaque_shapes).extend(opaque.map(|opaque| (layer, opaque)));
        }
    }

    fn layer(
        &mut self,
        index: usize,
        layer: &mut Layer,
        [quads, pictures, glyphs]: &mut [u32; 3],
        stats: &mut SyncStats,
    ) -> LayerPart {
        layer.take_clip_change();
        layer.take_offset_change();
        layer.take_native_view_change();
        LayerPart {
            index,
            place: layer.placement(),
            track: layer.track().cloned(),
            stores: [
                self.store(&mut layer.quads, quads, true, stats),
                self.store(&mut layer.pictures, pictures, false, stats),
                self.store(&mut layer.glyphs, glyphs, false, stats),
            ],
            native_view: layer.native_view(),
            shown: None,
        }
    }

    fn store<S: Pod + Default + PartialEq>(
        &mut self,
        store: &mut LazyStore<S>,
        room: &mut u32,
        whole: bool,
        stats: &mut SyncStats,
    ) -> StorePart {
        const { assert!(size_of::<S>() == size_of::<Cell>() && size_of::<Rect>() == 16) };
        let slots = store.slots() as u32;
        let outgrown = slots > *room;
        if outgrown {
            *room = slots.next_power_of_two().max(MIN_CAPACITY);
            store.invalidate();
        } else if slots == 0 {
            *room = 0;
        }
        let first = self.runs.len();
        let (runs, cells) = (&mut self.runs, &mut self.cells);
        store.flush(|run, rects, styles| {
            let mut tell = |changed: bool, column: &[Cell]| {
                if changed {
                    stats.add(size_of_val(column) as u64);
                }
                (changed || whole).then(|| {
                    cells.extend_from_slice(column);
                    cells.len() - column.len()
                })
            };
            runs.push(RunPart {
                rects: tell(run.rects, bytemuck::cast_slice(rects)),
                styles: tell(run.styles, bytemuck::cast_slice(styles)),
                run,
            });
        });
        StorePart {
            slots,
            room: outgrown.then_some(*room),
            runs: first..self.runs.len(),
        }
    }

    /// Returns the viewport of the scene, or `None` when the message is empty.
    pub fn viewport(&self) -> Option<Viewport> {
        self.viewport
    }

    /// Returns the layer indices in paint order, back to front.
    pub fn order(&self) -> &[u32] {
        &self.order
    }

    /// Returns the scroll view that takes each layer of `order` along.
    pub fn scroll_views(&self) -> &[Option<ScrollView>] {
        &self.scroll_views
    }

    /// Tells where each layer of `order` is among the masks. It is empty when there are none.
    pub fn masks(&self) -> &[Masking] {
        &self.masks
    }

    /// Returns the largest opaque box of each layer in the shape of a mask, if it has one.
    pub fn opaque_shapes(&self) -> &[(u32, Rect)] {
        &self.opaque_shapes
    }

    /// Iterates over the changed layers and their indices.
    pub fn layers(&self) -> impl Iterator<Item = LayerChange<'_>> {
        self.layers.iter().map(|part| {
            let [quads, pictures, glyphs] = &part.stores;
            LayerChange {
                index: part.index,
                place: part.place,
                track: part.track.as_ref(),
                quads: self.store_change(quads),
                pictures: self.store_change(pictures),
                glyphs: self.store_change(glyphs),
                native_view: part.native_view,
                shown: part.shown.clone().map(|shown| &self.shown[shown]),
            }
        })
    }

    fn store_change<S>(&self, part: &StorePart) -> StoreChange<'_, S> {
        StoreChange {
            slots: part.slots,
            room: part.room,
            runs: &self.runs[part.runs.clone()],
            cells: &self.cells,
            style: PhantomData,
        }
    }

    /// Returns the slots of the images removed, which `images` may reuse.
    pub fn removed_images(&self) -> &[u32] {
        &self.gone
    }

    /// Returns the images shown for the first time, or that have other pixels now, by slot.
    pub fn images(&self) -> &[(u32, Image)] {
        &self.images
    }

    /// Iterates over the changed regions of the images sent before, to be made after `images`.
    pub fn image_changes(&self) -> impl Iterator<Item = ImageChange<'_>> {
        self.patches.iter().map(|patch| ImageChange {
            slot: patch.slot,
            region: patch.region,
            rows: &self.texels[patch.texels.clone()],
        })
    }

    /// Returns the slot of the image that has the gradients of the scene, each in a row.
    pub fn ramps(&self) -> Option<u32> {
        self.ramps
    }

    pub fn atlas(&self) -> Option<AtlasChange<'_>> {
        self.atlas.as_ref().map(|part| AtlasChange {
            size: part.size,
            fresh: part.fresh,
            region: part.region,
            texels: &part.texels,
        })
    }

    /// Clears the message, once it was drawn.
    pub fn clear(&mut self) {
        let old = std::mem::take(self);
        *self = Self {
            viewport: None,
            order: cleared(old.order),
            scroll_views: cleared(old.scroll_views),
            masks: cleared(old.masks),
            opaque_shapes: cleared(old.opaque_shapes),
            layers: cleared(old.layers),
            runs: cleared(old.runs),
            cells: cleared(old.cells),
            shown: cleared(old.shown),
            gone: cleared(old.gone),
            images: cleared(old.images),
            patches: cleared(old.patches),
            texels: cleared(old.texels),
            ramps: None,
            atlas: None,
        };
    }
}

impl<'a, S: Pod> StoreChange<'a, S> {
    /// Returns whether a store with this many slots stays as it is.
    pub fn is_nothing(&self, slots: usize) -> bool {
        self.room.is_none() && self.runs.is_empty() && self.slots as usize == slots
    }

    /// Iterates over the changed runs, in order.
    pub fn runs(&self) -> impl Iterator<Item = RunChange<'a, S>> + use<'a, S> {
        let cells = self.cells;
        self.runs.iter().map(move |part| {
            let length = part.run.slots.len();
            let column =
                |first: Option<usize>| first.map_or(&[][..], |first| &cells[first..first + length]);
            RunChange {
                run: &part.run,
                rects: bytemuck::cast_slice(column(part.rects)),
                styles: bytemuck::cast_slice(column(part.styles)),
            }
        })
    }
}
