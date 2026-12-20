//! Columnar retained scene, with the record of what changed since the last frame.

mod atlas;
mod color;
mod dirty;
mod layer;

use std::ops::{Index, IndexMut};

pub use atlas::{Atlas, AtlasRegion};
pub use color::Rgba;
pub use dirty::{DirtyPages, PAGE_SLOTS};
pub use layer::{GlyphId, GlyphStyle, Layer, QuadId, QuadStyle, Rect, SlotId, Store};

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

/// Stack of layers; each layer becomes one draw call, in the order it was created.
#[derive(Default)]
pub struct Scene {
    layers: Vec<Layer>,
    pub atlas: Atlas,
}

impl Scene {
    pub fn new() -> Self {
        Self::default()
    }

    pub fn push_layer(&mut self) -> LayerId {
        self.layers.push(Layer::default());
        LayerId(self.layers.len() as u32 - 1)
    }

    pub fn layers(&self) -> &[Layer] {
        &self.layers
    }

    pub fn layers_mut(&mut self) -> &mut [Layer] {
        &mut self.layers
    }

    /// The layers to change and the atlas to read, at the same time.
    pub fn split(&mut self) -> (&mut [Layer], &Atlas) {
        (&mut self.layers, &self.atlas)
    }

    pub fn is_dirty(&self) -> bool {
        self.atlas.is_dirty() || self.layers.iter().any(Layer::is_dirty)
    }

    pub fn hit_test(&self, x: f32, y: f32) -> Option<Hit> {
        self.layers
            .iter()
            .enumerate()
            .rev()
            .find_map(|(index, layer)| {
                if layer.clip().is_some_and(|clip| !clip.contains(x, y)) {
                    return None;
                }
                let [dx, dy] = layer.offset();
                let quad = layer.quads.hit_test(x - dx, y - dy)?;
                Some(Hit {
                    layer: LayerId(index as u32),
                    quad,
                })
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
        assert!(!scene.is_dirty());

        scene[layer].quads.set_rect(id, rect);
        assert!(!scene.is_dirty(), "writing the same value is not a change");

        scene[layer].quads.set_position(id, 1.0, 0.0);
        assert!(scene.is_dirty());
    }
}
