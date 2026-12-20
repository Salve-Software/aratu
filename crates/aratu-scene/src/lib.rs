//! Columnar retained scene, with the record of what changed since the last frame.

mod atlas;
mod color;
mod dirty;
mod images;
mod layer;
mod transform;

use std::ops::{Index, IndexMut};

pub use atlas::{Atlas, AtlasRegion};
pub use color::Rgba;
pub use dirty::{DirtyPages, PAGE_SLOTS};
pub use images::{Image, ImageId, Images};
pub use layer::{
    GlyphId, GlyphStyle, ImageStyle, Layer, PictureId, PictureRun, QuadId, QuadStyle, Rect, SlotId,
    Store,
};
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

/// Layers and the order they paint in, back to front. A `LayerId` stays good while its layer
/// is in the scene, wherever the layer sits in that order.
#[derive(Default)]
pub struct Scene {
    layers: Vec<Layer>,
    order: Vec<LayerId>,
    free: Vec<u32>,
    reordered: bool,
    pub atlas: Atlas,
    pub images: Images,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    /// A new layer above every other.
    pub fn push_layer(&mut self) -> LayerId {
        let id = self.allocate();
        self.order.push(id);
        id
    }

    /// A new layer right above `below`, or under every other when there is none.
    pub fn insert_layer(&mut self, below: Option<LayerId>) -> LayerId {
        let at = below
            .and_then(|below| self.order.iter().position(|id| *id == below))
            .map_or(0, |at| at + 1);
        let id = self.allocate();
        self.order.insert(at, id);
        id
    }

    /// Takes a layer and everything in it out of the scene; its id may be given out again.
    pub fn remove_layer(&mut self, id: LayerId) {
        let Some(at) = self.order.iter().position(|listed| *listed == id) else {
            return;
        };
        self.order.remove(at);
        self.layers[id.index()] = Layer::default();
        self.free.push(id.0);
        self.reordered = true;
    }

    fn allocate(&mut self) -> LayerId {
        self.reordered = true;
        match self.free.pop() {
            Some(slot) => {
                self.layers[slot as usize].invalidate();
                LayerId(slot)
            }
            None => {
                self.layers.push(Layer::default());
                LayerId(self.layers.len() as u32 - 1)
            }
        }
    }

    /// The layers in paint order, back to front.
    pub fn order(&self) -> &[LayerId] {
        &self.order
    }

    pub fn take_reorder(&mut self) -> bool {
        std::mem::take(&mut self.reordered)
    }

    /// Every layer slot, indexed by `LayerId::index`; one whose layer was removed is empty.
    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn layers_mut(&mut self) -> &mut [Layer] {
        &mut self.layers
    }

    /// The layers to change and the atlas and images to read, at the same time.
    pub fn split(&mut self) -> (&mut [Layer], &Atlas, &Images) {
        (&mut self.layers, &self.atlas, &self.images)
    }

    pub fn is_dirty(&self) -> bool {
        self.reordered || self.atlas.is_dirty() || self.layers.iter().any(Layer::is_dirty)
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<Hit> {
        self.order.iter().rev().find_map(|id| {
            let layer = &self.layers[id.index()];
            if !layer.hit_testable() || layer.clip().is_some_and(|clip| !clip.contains(x, y)) {
                return None;
            }
            let [x, y] = layer.transform().invert([x, y])?;
            let [dx, dy] = layer.offset();
            let quad = layer.quads.hit_test(x - dx, y - dy)?;
            Some(Hit { layer: *id, quad })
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
        scene[above].set_clip(Some(Rect::new(0.0, 0.0, 4.0, 4.0)));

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

        scene.remove_layer(top);
        assert_eq!(scene.order(), [bottom, middle]);
        assert_eq!(scene.hit_test(5.0, 5.0).map(|hit| hit.quad), Some(covered));

        let under = scene.insert_layer(None);
        assert_eq!(under, top, "the freed id is given out again");
        assert_eq!(scene.order(), [under, bottom, middle]);
        assert!(scene[under].quads.is_empty());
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
