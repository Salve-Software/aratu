//! Layers that are seen as much as others are opaque.

use crate::LayerId;

/// The part that something has in a mask: its shape, which is not seen itself, or its content, which
/// is seen where the shape is opaque.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub struct MaskPart {
    /// A layer of the shape that stands for the mask. Its clip is around all that is seen.
    pub base: LayerId,
    pub is_shape: bool,
}

/// Where a layer is among the masks.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Masking {
    /// The part of the layer in the innermost mask that it is in.
    pub within: Option<MaskPart>,
    /// The part that all of a mask has in the one around it, for the base of the mask.
    pub around: Option<MaskPart>,
}

impl Masking {
    /// Returns the part that a layer has in the outermost mask inside of `outer`, or `None` for one
    /// that is in no other mask there. `masking` tells where other layers are.
    pub fn next_inside(
        self,
        outer: Option<MaskPart>,
        masking: impl Fn(LayerId) -> Self,
    ) -> Option<MaskPart> {
        let (mut inside, mut around) = (None, self.within);
        while around != outer {
            inside = around;
            around = masking(around?.base).around;
        }
        inside
    }
}

#[derive(Default)]
pub(crate) struct Masks {
    of_layers: Vec<Masking>,
    masked: usize,
}

impl Masks {
    pub(crate) fn is_empty(&self) -> bool {
        self.masked == 0
    }

    pub(crate) fn get(&self, layer: LayerId) -> Masking {
        let masking = self.of_layers.get(layer.index());
        masking.copied().unwrap_or_default()
    }

    // Returns whether it was somewhere else.
    pub(crate) fn set(&mut self, layer: LayerId, masking: Masking) -> bool {
        let before = self.get(layer);
        if before == masking {
            return false;
        }
        if layer.index() >= self.of_layers.len() {
            (self.of_layers).resize(layer.index() + 1, Masking::default());
        }
        self.of_layers[layer.index()] = masking;
        self.masked += usize::from(before == Masking::default());
        self.masked -= usize::from(masking == Masking::default());
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{Rect, Scene};

    #[test]
    fn a_layer_is_in_each_of_the_masks_around_it() {
        let mut scene = Scene::new();
        let [plain, outer, content, inner, deep] = std::array::from_fn(|_| scene.push_layer());
        let part = |base, is_shape| Some(MaskPart { base, is_shape });
        let within = |within| Masking {
            within,
            around: None,
        };
        scene.set_masking(outer, within(part(outer, true)));
        scene.set_masking(content, within(part(outer, false)));
        let inner_in_outer = Masking {
            within: part(inner, true),
            around: part(outer, false),
        };
        scene.set_masking(inner, inner_in_outer);
        scene.set_masking(deep, within(part(inner, false)));

        let next = |layer, around| {
            let masking = scene.masking(layer);
            masking.next_inside(around, |base| scene.masking(base))
        };
        assert_eq!(next(plain, None), None);
        assert_eq!(next(outer, None), part(outer, true));
        assert_eq!(next(content, None), part(outer, false));
        for layer in [inner, deep] {
            assert_eq!(next(layer, None), part(outer, false));
        }
        let in_outer = part(outer, false);
        assert_eq!(next(content, in_outer), None);
        assert_eq!(next(inner, in_outer), part(inner, true));
        assert_eq!(next(deep, in_outer), part(inner, false));
        assert_eq!(next(deep, part(inner, false)), None);
    }

    #[test]
    fn a_scene_has_masks_until_the_last_layer_leaves_them() {
        let mut scene = Scene::new();
        let [shape, content] = std::array::from_fn(|_| scene.push_layer());
        scene.take_reorder();
        assert!(!scene.has_masks());
        let part = |is_shape| Masking {
            within: Some(MaskPart {
                base: shape,
                is_shape,
            }),
            around: None,
        };
        scene.set_masking(shape, part(true));
        scene.set_masking(content, part(false));
        assert!(scene.has_masks() && scene.take_reorder());
        scene.set_masking(content, part(false));
        assert!(!scene.take_reorder(), "it is there already");

        scene.set_masking(content, Masking::default());
        scene.remove_layer(shape);
        assert!(!scene.has_masks() && scene.take_reorder());
    }

    #[test]
    fn a_shape_takes_no_hits_and_neither_does_what_it_hides_by_fading() {
        let mut scene = Scene::new();
        let [below, content, shape] = std::array::from_fn(|_| scene.push_layer());
        let rect = Rect::new(0.0, 0.0, 10.0, 10.0);
        for layer in [below, content, shape] {
            scene[layer].quads.insert(rect, crate::QuadStyle::default());
        }
        for (layer, is_shape) in [(content, false), (shape, true)] {
            let within = Some(MaskPart {
                base: shape,
                is_shape,
            });
            let around = None;
            scene.set_masking(layer, Masking { within, around });
        }
        let hit = |scene: &Scene| scene.hit_test(5.0, 5.0).map(|hit| hit.layer);
        assert_eq!(hit(&scene), Some(content));
        scene[shape].set_opacity(0.0);
        assert_eq!(hit(&scene), Some(below));
    }
}
