//! What changed in a scene, copied for a renderer on a thread of its own.

use std::marker::PhantomData;
use std::ops::Range;
use std::time::Instant;

use aratu_scene::{
    Atlas, AtlasRegion, GlyphStyle, Guest, Image, ImageStyle, Images, Layer, PictureRun, Placement,
    QuadStyle, Rect, Scene, SlotRun, Store, Track,
};
use bytemuck::Pod;

use crate::{SyncStats, Viewport};

/// Sixteen bytes of a column: a rectangle or a style.
type Cell = [u32; 4];

/// Slots a store is given room for at least.
const LEAST_ROOM: u32 = 16;
/// Bytes of a column of the message that are kept for the next one, once this one was taken.
const KEPT: usize = 64 << 10;

/// What a renderer was told of a scene so far, for whoever tells it.
#[derive(Default)]
pub struct Told {
    layers: Vec<ToldLayer>,
    images: Vec<Option<u32>>,
    removals: u64,
    atlas: Option<((u32, u32), u32)>,
    runs: Vec<PictureRun>,
}

/// The room each store of a layer was given, and whether the last that was told is told again.
#[derive(Clone, Copy, Default)]
struct ToldLayer {
    rooms: [u32; 3],
    owed: bool,
}

/// A message with what is new in a scene, to be drawn from without the scene.
#[derive(Default)]
pub struct Changes {
    viewport: Option<Viewport>,
    order: Vec<u32>,
    layers: Vec<LayerPart>,
    runs: Vec<RunPart>,
    cells: Vec<Cell>,
    shown: Vec<PictureRun>,
    gone: Vec<u32>,
    images: Vec<(u32, Image)>,
    atlas: Option<AtlasPart>,
    texels: Vec<u8>,
}

struct LayerPart {
    index: usize,
    place: Placement,
    track: Option<Track>,
    stores: [StorePart; 3],
    guest: Option<Guest>,
    shown: Option<Range<usize>>,
}

struct StorePart {
    slots: u32,
    room: Option<u32>,
    runs: Range<usize>,
}

/// A run of slots, and where the columns that are told of it start among the cells.
struct RunPart {
    run: SlotRun,
    rects: Option<usize>,
    styles: Option<usize>,
}

struct AtlasPart {
    size: (u32, u32),
    fresh: bool,
    region: AtlasRegion,
}

/// The place a layer has now, and what is new in its stores.
pub struct LayerChange<'a> {
    pub index: usize,
    pub place: Placement,
    pub track: Option<&'a Track>,
    pub quads: StoreChange<'a, QuadStyle>,
    pub pictures: StoreChange<'a, ImageStyle>,
    pub glyphs: StoreChange<'a, GlyphStyle>,
    pub guest: Option<Guest>,
    pub shown: Option<&'a [PictureRun]>,
}

/// How many slots a store has, and the room it needs if what it had is too little for them.
pub struct StoreChange<'a, S> {
    pub slots: u32,
    pub room: Option<u32>,
    runs: &'a [RunPart],
    cells: &'a [Cell],
    style: PhantomData<S>,
}

/// A run of slots with its columns; the one that did not change is empty, but for boxes.
pub struct RunChange<'a, S> {
    pub run: &'a SlotRun,
    pub rects: &'a [Rect],
    pub styles: &'a [S],
}

/// A part of the glyph atlas, row after row, of an atlas unlike the one before if it is fresh.
pub struct AtlasChange<'a> {
    pub size: (u32, u32),
    pub fresh: bool,
    pub region: AtlasRegion,
    pub texels: &'a [u8],
}

impl Told {
    /// Puts what is new in the message, along with what is still in it, and leaves the scene clean.
    pub fn tell(
        &mut self,
        scene: &mut Scene,
        viewport: Viewport,
        changes: &mut Changes,
    ) -> SyncStats {
        let mut stats = SyncStats::default();
        self.take_back(scene, changes);
        scene.take_reorder();
        changes.viewport = Some(viewport);
        (changes.order).extend(scene.order().iter().map(|id| id.index() as u32));

        let removed = self.leave_images(&scene.images, changes);
        let now = Instant::now();
        let (layers, _, images) = scene.split_mut();
        for (index, layer) in layers.iter_mut().enumerate() {
            if index == self.layers.len() {
                self.layers.push(ToldLayer::default());
                layer.invalidate();
            }
            let told = &mut self.layers[index];
            let [quads, pictures, glyphs] = told.rooms;
            let owed = std::mem::take(&mut told.owed);
            let listed = owed || layer.pictures.is_dirty() || left(pictures, &layer.pictures);
            let is_news = listed || left(quads, &layer.quads) || left(glyphs, &layer.glyphs);
            let is_news = is_news || layer.is_dirty();
            layer.advance(now);
            let first = changes.shown.len();
            if listed || removed {
                layer.pictures.runs(&mut self.runs);
            }
            if is_news {
                let part = changes.layer(index, layer, &mut told.rooms, &mut stats);
                changes.layers.push(part);
            }
            if listed && let Some(part) = changes.layers.last_mut() {
                changes.shown.extend_from_slice(&self.runs);
                part.shown = Some(first..changes.shown.len());
            }
            if listed || removed {
                self.bring_images(images, changes, &mut stats);
            }
        }
        self.tell_atlas(&mut scene.atlas, changes, &mut stats);
        stats
    }

    /// Takes what nobody came for as new once more, but for the images, which wait in the message.
    fn take_back(&mut self, scene: &mut Scene, changes: &mut Changes) {
        for part in changes.layers.drain(..) {
            let (told, layer) = (
                &mut self.layers[part.index],
                &mut scene.layers_mut()[part.index],
            );
            told.owed = true;
            for (room, store) in told.rooms.iter_mut().zip(&part.stores) {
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
        changes.runs.clear();
        changes.cells.clear();
        changes.shown.clear();
        changes.texels.clear();
    }

    /// Tells which images left the scene since the last time, and whether any did.
    fn leave_images(&mut self, images: &Images, changes: &mut Changes) -> bool {
        let removals = images.removals();
        if std::mem::replace(&mut self.removals, removals) == removals {
            return false;
        }
        for (slot, told) in (0..).zip(&mut self.images) {
            let current = images.slot(slot).map(|(generation, _)| generation);
            if told.take_if(|told| Some(*told) != current).is_none() {
                continue;
            }
            match changes
                .images
                .iter()
                .position(|(coming, _)| *coming == slot)
            {
                Some(at) => drop(changes.images.swap_remove(at)),
                None => changes.gone.push(slot),
            }
        }
        true
    }

    /// Sends along the images of the last runs listed that were not told before.
    fn bring_images(&mut self, images: &Images, changes: &mut Changes, stats: &mut SyncStats) {
        for slot in self.runs.iter().map(|run| run.image) {
            let Some((generation, image)) = images.slot(slot) else {
                continue;
            };
            let at = slot as usize;
            if at >= self.images.len() {
                self.images.resize(at + 1, None);
            }
            if self.images[at].is_none() {
                self.images[at] = Some(generation);
                stats.add(image.pixels().len() as u64);
                changes.images.push((slot, image.clone()));
            }
        }
    }

    /// Tells the glyphs that changed, or all of them when the atlas grew or was packed.
    fn tell_atlas(&mut self, atlas: &mut Atlas, changes: &mut Changes, stats: &mut SyncStats) {
        let (size, generation) = (atlas.size(), atlas.generation());
        let fresh = self.atlas != Some((size, generation));
        if fresh {
            atlas.take_dirty();
            atlas.invalidate();
        }
        let Some(region) = atlas.take_dirty() else {
            return;
        };
        let (across, width) = (size.0 as usize, region.width as usize);
        let rows = atlas.pixels().chunks_exact(across);
        let rows = (rows.skip(region.y as usize)).take(region.height as usize);
        changes.texels.reserve(width * region.height as usize);
        for row in rows {
            let first = region.x as usize;
            changes.texels.extend_from_slice(&row[first..first + width]);
        }
        stats.add(changes.texels.len() as u64);
        self.atlas = Some((size, generation));
        changes.atlas = Some(AtlasPart {
            size,
            fresh,
            region,
        });
    }
}

/// Whether a store that was given room has nothing in it any more.
fn left<S: Copy + Default + PartialEq>(room: u32, store: &Store<S>) -> bool {
    room > 0 && store.slots() == 0
}

/// The column without what was in it, and without its memory if that is a lot.
fn emptied<T>(mut column: Vec<T>) -> Vec<T> {
    column.clear();
    match column.capacity() * size_of::<T>() > KEPT {
        true => Vec::new(),
        false => column,
    }
}

impl Changes {
    fn layer(
        &mut self,
        index: usize,
        layer: &mut Layer,
        [quads, pictures, glyphs]: &mut [u32; 3],
        stats: &mut SyncStats,
    ) -> LayerPart {
        layer.take_clip_change();
        layer.take_offset_change();
        layer.take_guest_change();
        LayerPart {
            index,
            place: layer.placement(),
            track: layer.track().cloned(),
            stores: [
                self.store(&mut layer.quads, quads, true, stats),
                self.store(&mut layer.pictures, pictures, false, stats),
                self.store(&mut layer.glyphs, glyphs, false, stats),
            ],
            guest: layer.guest(),
            shown: None,
        }
    }

    /// What changed in a store, or all of it in a larger room; `whole` runs have both columns.
    fn store<S: Pod + Default + PartialEq>(
        &mut self,
        store: &mut Store<S>,
        room: &mut u32,
        whole: bool,
        stats: &mut SyncStats,
    ) -> StorePart {
        const { assert!(size_of::<S>() == size_of::<Cell>() && size_of::<Rect>() == 16) };
        let slots = store.slots() as u32;
        let outgrown = slots > *room;
        if outgrown {
            *room = slots.next_power_of_two().max(LEAST_ROOM);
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

    /// The drawing area the scene was told for; `None` when there is nothing in the message.
    pub fn viewport(&self) -> Option<Viewport> {
        self.viewport
    }

    /// The numbers of the layers in paint order, back to front.
    pub fn order(&self) -> &[u32] {
        &self.order
    }

    /// The layers with something new, by their numbers.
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
                guest: part.guest,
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

    /// The slots of the images that left, before any that `images` brings to the same ones.
    pub fn gone(&self) -> &[u32] {
        &self.gone
    }

    /// Images that are shown for the first time, by their slots.
    pub fn images(&self) -> &[(u32, Image)] {
        &self.images
    }

    pub fn atlas(&self) -> Option<AtlasChange<'_>> {
        self.atlas.as_ref().map(|part| AtlasChange {
            size: part.size,
            fresh: part.fresh,
            region: part.region,
            texels: &self.texels,
        })
    }

    /// Empties the message, for who drew from it.
    pub fn clear(&mut self) {
        let old = std::mem::take(self);
        *self = Self {
            viewport: None,
            order: emptied(old.order),
            layers: emptied(old.layers),
            runs: emptied(old.runs),
            cells: emptied(old.cells),
            shown: emptied(old.shown),
            gone: emptied(old.gone),
            images: emptied(old.images),
            atlas: None,
            texels: emptied(old.texels),
        };
    }
}

impl<'a, S: Pod> StoreChange<'a, S> {
    /// The runs of slots that changed, in order.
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
