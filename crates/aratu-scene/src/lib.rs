//! A retained scene in columns, which records what changed since the last frame.

mod atlas;
mod clip;
mod color;
mod corners;
mod digest;
mod dirty;
mod free_slots;
mod glyph;
mod gradient;
mod hit_area;
mod images;
mod layer;
mod lazy_store;
mod mask;
mod material;
mod picture;
mod quad;
mod radii;
mod ramps;
mod rare_vec;
mod rect;
mod seen_color;
mod shapes;
mod shelves;
mod store;
mod texels;
mod track;
mod transform;

use std::ops::{Index, IndexMut};
use std::time::Instant;

use mask::Masks;

pub use atlas::{Atlas, AtlasChange, RegionMoves};
pub use clip::{Clip, RoundCorner};
pub use color::Rgba;
pub use corners::Corners;
pub use dirty::{DirtyPages, PAGE_SLOTS, SlotRun};
pub use free_slots::FreeSlots;
pub use glyph::GlyphStyle;
pub use gradient::{Along, ColorStop, Gradient};
pub use hit_area::HitArea;
pub use images::{Image, ImageId, Images, SharedPixels};
pub use layer::{Layer, NativeViewFrame};
pub use lazy_store::LazyStore;
pub use mask::{MaskPart, Masking};
pub use material::{GlassGroup, Material, MaterialKind};
pub use picture::{ImageStyle, PictureRun};
pub use quad::{QuadKind, QuadStyle};
pub use radii::Radii;
pub use ramps::{RampRow, Ramps};
pub use rare_vec::RareVec;
pub use rect::Rect;
pub use shapes::{LineCap, LineJoin, OutlineStep, ShapeKind, ShapeStep, ShapeTrack, ShapeTracks};
pub use shelves::Shelves;
pub use store::{GlyphId, PictureId, QuadId, SlotId, Store};
pub use texels::{AtlasTexels, TexelRegion};
pub use track::{Placement, Track};
pub use transform::Transform;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct LayerId(u32);

impl LayerId {
    pub fn index(self) -> usize {
        self.0 as usize
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Hit {
    pub layer: LayerId,
    pub quad: QuadId,
}

/// A scroll view, which takes along what is in it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ScrollView {
    /// A layer with the place and the clip of its content.
    pub base: LayerId,
    /// Whether it goes sideways, and up and down.
    pub scrolls: [bool; 2],
}

/// The layers of the screen and their paint order.
#[derive(Default)]
pub struct Scene {
    layers: Vec<Layer>,
    scroll_views: Vec<Option<ScrollView>>,
    masks: Masks,
    order: Vec<LayerId>,
    free: Vec<u32>,
    reordered: bool,
    has_played: bool,
    pub atlas: Atlas,
    pub images: Images,
    pub ramps: Ramps,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    /// Adds a layer on top of the others.
    pub fn push_layer(&mut self) -> LayerId {
        let id = self.allocate();
        self.order.push(id);
        id
    }

    /// Adds a layer right above `below`, or under every other one.
    pub fn insert_layer(&mut self, below: Option<LayerId>) -> LayerId {
        let at = below
            .and_then(|below| self.order.iter().rposition(|id| *id == below))
            .map_or(0, |at| at + 1);
        let id = self.allocate();
        self.order.insert(at, id);
        id
    }

    /// Adds a layer right under another.
    pub fn insert_layer_under(&mut self, above: LayerId) -> LayerId {
        let at = self.order.iter().position(|id| *id == above);
        let id = self.allocate();
        self.order.insert(at.unwrap_or(0), id);
        id
    }

    /// Removes a layer and its content.
    pub fn remove_layer(&mut self, id: LayerId) {
        let Some(at) = self.position_from_an_end(id) else {
            return;
        };
        self.order.remove(at);
        self.layers[id.index()] = Layer::default();
        self.scroll_views[id.index()] = None;
        self.masks.set(id, Masking::default());
        self.free.push(id.0);
        self.reordered = true;
    }

    // Layers that go together do so from the first or from the last.
    fn position_from_an_end(&self, id: LayerId) -> Option<usize> {
        let mut ends = self.order.iter().zip(self.order.iter().rev());
        let at = ends.position(|(first, last)| *first == id || *last == id)?;
        let is_from_first = self.order[at] == id;
        Some(if is_from_first {
            at
        } else {
            self.order.len() - 1 - at
        })
    }

    /// Moves layers right over another, in the order that they have here.
    pub fn raise(&mut self, layers: &[LayerId], over: LayerId) {
        if layers.is_empty() {
            return;
        }
        let mut is_listed = vec![false; self.layers.len()];
        for layer in layers {
            is_listed[layer.index()] = true;
        }
        self.order.retain(|id| !is_listed[id.index()]);
        let under = self.order.iter().position(|id| *id == over);
        let at = under.map_or(0, |under| under + 1);
        self.order.splice(at..at, layers.iter().copied());
        self.reordered = true;
    }

    /// Gives groups of layers a new paint order among themselves. Each goes whole to where the
    /// lowest layer of one of them was.
    pub fn arrange(&mut self, groups: &[Vec<LayerId>]) {
        let mut group_of = vec![None; self.layers.len()];
        for (at, group) in groups.iter().enumerate() {
            for layer in group {
                group_of[layer.index()] = Some(at);
            }
        }
        let (mut next, mut is_placed) = (groups.iter(), vec![false; groups.len()]);
        let mut order = Vec::with_capacity(self.order.len());
        for layer in &self.order {
            let Some(group) = group_of[layer.index()] else {
                order.push(*layer);
                continue;
            };
            if !std::mem::replace(&mut is_placed[group], true) {
                order.extend(next.next().into_iter().flatten());
            }
        }
        self.reordered |= order != self.order;
        self.order = order;
    }

    fn allocate(&mut self) -> LayerId {
        self.reordered = true;
        if let Some(slot) = self.free.pop() {
            self.layers[slot as usize].invalidate();
            LayerId(slot)
        } else {
            self.layers.push(Layer::default());
            self.scroll_views.push(None);
            LayerId(self.layers.len() as u32 - 1)
        }
    }

    /// Tells which scroll view takes a layer along, for the backends that move them together.
    pub fn set_scroll_view(&mut self, layer: LayerId, view: Option<ScrollView>) {
        self.scroll_views[layer.index()] = view;
    }

    pub fn scroll_view(&self, layer: LayerId) -> Option<ScrollView> {
        self.scroll_views[layer.index()]
    }

    /// Tells where a layer is among the masks. Those of one mask follow each other in the paint order,
    /// but for the shape and the content, which may alternate.
    pub fn set_masking(&mut self, layer: LayerId, masking: Masking) {
        self.reordered |= self.masks.set(layer, masking);
    }

    pub fn masking(&self, layer: LayerId) -> Masking {
        self.masks.get(layer)
    }

    pub fn has_masks(&self) -> bool {
        !self.masks.is_empty()
    }

    /// Returns whether a layer takes no touches for its mask: the shape of one, or what one hides.
    pub fn is_hidden_by_its_mask(&self, layer: LayerId, now: Instant) -> bool {
        let mut masking = self.masks.get(layer);
        while let Some(MaskPart { base, is_shape }) = masking.within {
            if is_shape || self[base].placement_at(now).opacity <= 0.0 {
                return true;
            }
            masking.within = self.masks.get(base).around;
        }
        false
    }

    /// Returns the layers in paint order, back to front.
    pub fn order(&self) -> &[LayerId] {
        &self.order
    }

    pub fn take_reorder(&mut self) -> bool {
        std::mem::take(&mut self.reordered)
    }

    /// Returns every layer slot, indexed by `LayerId::index`; the slot of a removed layer is empty.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn layers_mut(&mut self) -> &mut [Layer] {
        &mut self.layers
    }

    /// Borrows the layers mutably, and what they refer to.
    pub fn split_mut(&mut self) -> (&mut [Layer], &Atlas, &Images, &Ramps) {
        (&mut self.layers, &self.atlas, &self.images, &self.ramps)
    }

    /// Returns the style of a quad that shows a gradient. The quad has to be in the scene before
    /// this is asked for another one.
    pub fn gradient_style(&mut self, gradient: &Gradient) -> QuadStyle {
        let style = gradient.style();
        if !style.is_ramp() {
            return style;
        }
        let style = self.ramps.find(gradient).or_else(|| {
            if self.ramps.is_full() {
                let layers = self.layers.iter();
                (self.ramps).keep_those_in(layers.flat_map(|layer| layer.quads.styles()));
            }
            self.ramps.add(gradient)
        });
        style.unwrap_or_else(|| gradient.closest_in_two_colors())
    }

    /// Paints the gradients that are new, and returns the slot of the image that has them, each in
    /// the row of its number.
    pub fn paint_ramps(&mut self) -> Option<u32> {
        self.ramps.paint(&mut self.images)
    }

    /// Makes room in the atlas for a region of `need`, keeping what is drawn or `pinned`.
    pub fn make_room(
        &mut self,
        need: [u32; 2],
        pinned: impl IntoIterator<Item = [u16; 4]>,
    ) -> Option<AtlasChange> {
        if self.atlas.grow_for(need) {
            Some(AtlasChange::Grown)
        } else {
            self.pack_for(need, pinned.into_iter().map(atlas::region_key).collect())
        }
    }

    fn pack_for(&mut self, need: [u32; 2], mut used: Vec<u64>) -> Option<AtlasChange> {
        for layer in &self.layers {
            used.extend(layer.glyphs.regions().map(atlas::region_key));
        }
        used.sort_unstable();
        used.dedup();
        let room = self.atlas.make_room(need, &used)?;
        if let AtlasChange::Packed(moves) = &room {
            for layer in &mut self.layers {
                if let Some(glyphs) = layer.glyphs.as_mut() {
                    glyphs.apply_moves(moves);
                }
            }
        }
        Some(room)
    }

    pub fn is_dirty(&self) -> bool {
        self.reordered
            || self.atlas.is_dirty()
            || self.images.is_dirty()
            || self.layers.iter().any(Layer::is_dirty)
    }

    /// Moves a layer along a track.
    pub fn play_track(&mut self, id: LayerId, track: Track) {
        self.has_played = true;
        self[id].set_track(track);
    }

    /// Returns whether a layer is still moving along a track.
    pub fn is_playing(&self) -> bool {
        let playing = |layer: &Layer| layer.track().is_some();
        self.has_played && self.layers.iter().any(playing)
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<Hit> {
        self.hit_test_where([x, y], Instant::now(), |_| true)
    }

    /// Returns the topmost quad at a point and a time among those that `is_found` accepts.
    pub fn hit_test_where(
        &self,
        [x, y]: [f32; 2],
        now: Instant,
        is_found: impl Fn(Hit) -> bool,
    ) -> Option<Hit> {
        let has_masks = self.has_masks();
        self.order.iter().rev().find_map(|id| {
            let layer = &self.layers[id.index()];
            let place = layer.placement_at(now);
            if !layer.hit_testable() || place.opacity <= 0.0 {
                return None;
            }
            let cut = place.clip.is_some_and(|clip| !clip.contains(x, y));
            if cut || has_masks && self.is_hidden_by_its_mask(*id, now) {
                return None;
            }
            let [x, y] = place.transform.invert([x, y])?;
            let [dx, dy] = place.offset;
            let quads = layer.quads.quads_at(x - dx, y - dy, place.stretch);
            let mut hits = quads.map(|quad| Hit { layer: *id, quad });
            hits.find(|hit| is_found(*hit))
        })
    }
}

impl Index<LayerId> for Scene {
    type Output = Layer;

    fn index(&self, id: LayerId) -> &Layer {
        &self.layers[id.index()]
    }
}

impl IndexMut<LayerId> for Scene {
    fn index_mut(&mut self, id: LayerId) -> &mut Layer {
        &mut self.layers[id.index()]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn quad(x: f32, y: f32) -> (Rect, QuadStyle) {
        (
            Rect::new(x, y, 10.0, 10.0),
            QuadStyle::fill(Rgba::rgb(255, 0, 0)),
        )
    }

    #[test]
    fn hit_test_prefers_the_top_layer_and_the_last_quad() {
        let mut scene = Scene::new();
        let below = scene.push_layer();
        let above = scene.push_layer();
        let (rect, style) = quad(0.0, 0.0);
        let first = scene[below].quads.insert(rect, style);
        let second = scene[below].quads.insert(rect, style);

        assert_eq!(
            scene.hit_test(5.0, 5.0),
            Some(Hit {
                layer: below,
                quad: second
            })
        );

        let top = scene[above].quads.insert(rect, style);
        assert_eq!(
            scene.hit_test(5.0, 5.0),
            Some(Hit {
                layer: above,
                quad: top
            })
        );

        scene[above].quads.remove(top);
        scene[below].quads.remove(second);
        assert_eq!(
            scene.hit_test(5.0, 5.0),
            Some(Hit {
                layer: below,
                quad: first
            })
        );
        assert_eq!(scene.hit_test(15.0, 5.0), None);
    }

    #[test]
    #[ignore = "prints timings: cargo test --release -p aratu-scene time_ -- --ignored --nocapture"]
    fn time_making_room_in_the_atlas() {
        for shown in [1_000, 10_000, 100_000_usize] {
            let mut scene = Scene::new();
            let layer = scene.push_layer();
            scene.atlas = Atlas::new(1024, 1024);
            let mut regions = Vec::new();
            while let Some(at) = scene.atlas.allocate(24, 36) {
                scene.atlas.write(at, &[200; 24 * 36]);
                regions.push(at);
            }
            for at in 0..shown {
                let [x, y, w, h] = regions[at % 300];
                let style = GlyphStyle::new(x, y, w, h, Rgba::BLACK);
                scene[layer]
                    .glyphs
                    .insert(Rect::new(0.0, 0.0, 24.0, 36.0), style);
            }
            let start = std::time::Instant::now();
            let grown = scene.make_room([24, 36], []);
            let growing = start.elapsed();
            while scene.atlas.allocate(24, 36).is_some() {}
            let start = std::time::Instant::now();
            let packed = scene.make_room([24, 36], []);
            let packing = start.elapsed();
            assert!(matches!(grown, Some(AtlasChange::Grown)));
            assert!(matches!(packed, Some(AtlasChange::Packed(_))));
            println!("{shown} glyphs of 300 rasters: grown in {growing:?}, packed in {packing:?}");
        }
    }

    #[test]
    fn glyphs_follow_the_atlas_when_it_is_packed() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        scene.atlas = Atlas::new(1024, 2048);
        let mut glyph = |value: u8, height: u32| {
            let at = scene.atlas.allocate(100, height).expect("room");
            scene.atlas.write(at, &vec![value; 100 * height as usize]);
            let [x, y, w, h] = at;
            let rect = Rect::new(f32::from(value), 0.0, 100.0, height as f32);
            let style = GlyphStyle::new(x, y, w, h, Rgba::BLACK);
            scene[layer].glyphs.insert(rect, style)
        };
        let ids: Vec<GlyphId> = (0..9).map(|at| glyph(at + 1, 20 + u32::from(at))).collect();
        for id in &ids[..7] {
            scene[layer].glyphs.remove(*id);
        }
        scene[layer].glyphs.flush_styles(|_, _| {});

        let room = scene.make_room([100, 20], []);

        assert!(matches!(room, Some(AtlasChange::Packed(_))));
        assert_eq!(scene.atlas.used_height(), 28, "the two left share a shelf");
        for (at, id) in ids.iter().enumerate().skip(7) {
            let [x, y, w, h] = scene[layer].glyphs.style(*id).unwrap().atlas;
            assert_eq!([w, h], [100, 20 + at as u16]);
            let first = scene.atlas.texels().row([x, y].map(u32::from), 1);
            assert_eq!(first, [at as u8 + 1]);
        }
        assert!(scene[layer].glyphs.is_dirty());
    }

    #[test]
    fn an_overlay_can_pass_hits_through_without_changing_draw_order() {
        let mut scene = Scene::new();
        let below = scene.push_layer();
        let above = scene.push_layer();
        let (rect, style) = quad(0.0, 0.0);
        scene[below].quads.insert(rect, style);
        scene[above].quads.insert(rect, style);
        scene[above].set_hit_testable(false);
        assert_eq!(scene.hit_test(2.0, 2.0).unwrap().layer, below);
        assert_eq!(scene.order(), &[below, above]);
        scene[above].set_hit_testable(true);
        assert_eq!(scene.hit_test(2.0, 2.0).unwrap().layer, above);
        scene[above].set_hit_testable(false);
        scene.remove_layer(above);
        let reused = scene.push_layer();
        assert!(scene[reused].hit_testable());
    }

    #[test]
    fn hit_test_stops_at_the_clip_of_a_layer() {
        let mut scene = Scene::new();
        let below = scene.push_layer();
        let above = scene.push_layer();
        let (rect, style) = quad(0.0, 0.0);
        let under = scene[below].quads.insert(rect, style);
        let over = scene[above].quads.insert(rect, style);
        scene[above].set_clip(Some(Rect::new(0.0, 0.0, 4.0, 4.0).into()));

        let inside = Hit {
            layer: above,
            quad: over,
        };
        let outside = Hit {
            layer: below,
            quad: under,
        };
        assert_eq!(scene.hit_test(2.0, 2.0), Some(inside));
        assert_eq!(scene.hit_test(6.0, 6.0), Some(outside));
    }

    #[test]
    fn a_layer_inserted_below_another_is_hit_after_it() {
        let mut scene = Scene::new();
        let bottom = scene.push_layer();
        let top = scene.push_layer();
        let middle = scene.insert_layer(Some(bottom));
        let (rect, style) = quad(0.0, 0.0);
        let covered = scene[middle].quads.insert(rect, style);
        assert_eq!(scene.order(), [bottom, middle, top]);
        assert_eq!(scene.hit_test(5.0, 5.0).map(|hit| hit.quad), Some(covered));

        let above = scene[top].quads.insert(rect, style);
        assert_eq!(scene.hit_test(5.0, 5.0).map(|hit| hit.quad), Some(above));

        let view = ScrollView {
            base: bottom,
            scrolls: [false, true],
        };
        scene.set_scroll_view(top, Some(view));
        scene.remove_layer(top);
        assert_eq!(scene.order(), [bottom, middle]);
        assert_eq!(scene.hit_test(5.0, 5.0).map(|hit| hit.quad), Some(covered));

        let under = scene.insert_layer(None);
        assert_eq!(under, top, "the freed id is given out again");
        assert_eq!(scene.scroll_view(under), None);
        assert_eq!(scene.order(), [under, bottom, middle]);
        assert!(scene[under].quads.is_empty());
    }

    #[test]
    fn layers_change_places_among_the_ones_that_stay() {
        let mut scene = Scene::new();
        let [first, second, third, fourth] = std::array::from_fn(|_| scene.push_layer());
        scene.take_reorder();

        scene.arrange(&[vec![fourth], vec![second]]);
        assert_eq!(scene.order(), [first, fourth, third, second]);
        assert!(scene.take_reorder());

        scene.arrange(&[vec![fourth], vec![second]]);
        assert!(!scene.take_reorder(), "they are in that order already");
    }

    #[test]
    fn layers_are_raised_right_over_another() {
        let mut scene = Scene::new();
        let [first, second, third, fourth] = std::array::from_fn(|_| scene.push_layer());
        scene.raise(&[first, second], third);
        assert_eq!(scene.order(), [third, first, second, fourth]);
        scene.take_reorder();
        scene.raise(&[], third);
        assert!(!scene.take_reorder());
    }

    #[test]
    fn layers_that_change_places_together_stay_together() {
        let mut scene = Scene::new();
        let [first, second, third, fourth] = std::array::from_fn(|_| scene.push_layer());
        scene.arrange(&[vec![fourth], vec![first, third]]);
        assert_eq!(scene.order(), [fourth, second, first, third]);
        scene.arrange(&[vec![first, third], vec![fourth]]);
        assert_eq!(scene.order(), [first, third, second, fourth]);
    }

    #[test]
    fn hit_test_follows_the_layer_transform() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let (rect, style) = quad(10.0, 10.0);
        let id = scene[layer].quads.insert(rect, style);
        scene[layer].set_transform(Transform::around([15.0, 15.0], 2.0, 0.0));

        assert_eq!(
            scene.hit_test(6.0, 6.0).map(|hit| hit.quad),
            Some(id),
            "grown"
        );
        assert_eq!(scene.hit_test(26.0, 26.0), None, "past the grown corner");
    }

    #[test]
    fn hit_test_follows_the_layer_offset() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let (rect, style) = quad(0.0, 0.0);
        let id = scene[layer].quads.insert(rect, style);
        scene[layer].set_offset([100.0, 50.0]);

        assert_eq!(scene.hit_test(5.0, 5.0), None);
        assert_eq!(scene.hit_test(105.0, 55.0), Some(Hit { layer, quad: id }));
    }

    #[test]
    fn a_flushed_scene_is_clean_until_something_changes() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let (rect, style) = quad(0.0, 0.0);
        let id = scene[layer].quads.insert(rect, style);
        assert!(scene.is_dirty());

        scene[layer].quads.flush_rects(|_, _| {});
        scene[layer].quads.flush_styles(|_, _| {});
        scene[layer].take_offset_change();
        scene.take_reorder();
        assert!(!scene.is_dirty());

        scene[layer].quads.set_rect(id, rect);
        assert!(!scene.is_dirty(), "writing the same value is not a change");

        scene[layer].quads.set_position(id, 1.0, 0.0);
        assert!(scene.is_dirty());
    }
}
