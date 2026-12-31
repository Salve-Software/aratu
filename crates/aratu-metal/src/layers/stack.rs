//! The nodes in the order of the scene. Those of a mask are in two of their own: the shape in the one
//! that masks the other.

use std::collections::BTreeMap;

use aratu_scene::{MaskPart, Masking, Scene};
use objc2::Message;
use objc2::rc::Retained;
use objc2_quartz_core::CALayer;

use super::nodes::new_node;
use super::scene_layer::SceneLayer;

// Which side of which mask a node is on, and where in the paint order it was put last.
pub(super) type Place = (Option<MaskPart>, usize);

struct MaskNodes {
    content: Retained<CALayer>,
    shape: Retained<CALayer>,
    place: Option<Place>,
    is_used: bool,
}

#[derive(Default)]
pub(super) struct Stack {
    order: Vec<usize>,
    maskings: Vec<Masking>,
    masks: BTreeMap<usize, MaskNodes>,
}

struct Pile<'a> {
    around: &'a CALayer,
    side: Option<MaskPart>,
    below: Option<Retained<CALayer>>,
    highest: Option<usize>,
}

impl MaskNodes {
    fn new() -> Self {
        let [content, shape] = [new_node(), new_node()];
        // SAFETY: the shape is a new layer, which is in no other.
        unsafe { content.setMask(Some(&shape)) };
        Self {
            content,
            shape,
            place: None,
            is_used: true,
        }
    }
}

impl Pile<'_> {
    // A layer with a `zPosition` takes 2.4 times as much to commit when it moves, so the order of
    // the scene is that of the sublayers.
    fn put(&mut self, node: &CALayer, before: Option<Place>, at: usize) -> Place {
        let before = before.filter(|(side, _)| *side == self.side);
        let before = before.map(|(_, at)| at);
        if before.is_some() && before > self.highest {
            self.highest = before;
        } else if let Some(below) = &self.below {
            self.around.insertSublayer_above(node, Some(below));
        } else {
            self.around.insertSublayer_atIndex(node, 0);
        }
        self.below = Some(node.retain());
        (self.side, at)
    }
}

impl Stack {
    pub(super) fn takes_another_order(&mut self, scene: &mut Scene) -> bool {
        scene.take_reorder();
        let order = scene.order().iter().map(|id| id.index());
        let mut is_other = !order.clone().eq(self.order.iter().copied());
        if is_other {
            self.order.clear();
            self.order.extend(order);
        }
        if scene.has_masks() || !self.maskings.is_empty() {
            let before = std::mem::take(&mut self.maskings);
            if scene.has_masks() {
                (self.maskings).resize(scene.layers().len(), Masking::default());
                for layer in scene.order() {
                    self.maskings[layer.index()] = scene.masking(*layer);
                }
            }
            is_other |= self.maskings != before;
        }
        is_other
    }

    pub(super) fn order(&self) -> &[usize] {
        &self.order
    }

    pub(super) fn arrange(&mut self, root: &CALayer, layers: &mut [SceneLayer]) {
        for blank in layers.iter_mut().filter(|layer| layer.is_blank()) {
            if let Some(holder) = blank.holder_mut() {
                holder.set_place_in_stack(None);
            }
        }
        for mask in self.masks.values_mut() {
            mask.is_used = false;
        }
        let places: Vec<usize> = (0..self.order.len()).collect();
        self.pile_up(layers, &places, (root, None));
        self.masks.retain(|_, mask| {
            if !mask.is_used {
                mask.content.removeFromSuperlayer();
            }
            mask.is_used
        });
    }

    fn part_of(&self, place: usize, outer: Option<MaskPart>) -> Option<MaskPart> {
        let masking = |index: usize| self.maskings.get(index).copied().unwrap_or_default();
        let own: Masking = masking(self.order[place]);
        own.next_inside(outer, |base| masking(base.index()))
    }

    fn pile_up(
        &mut self,
        layers: &mut [SceneLayer],
        places: &[usize],
        (around, side): (&CALayer, Option<MaskPart>),
    ) {
        let (below, highest) = (None, None);
        let mut pile = Pile {
            around,
            side,
            below,
            highest,
        };
        let mut rest = places;
        while let [first, ..] = rest {
            let base_of = |place: &usize| self.part_of(*place, side).map(|part| part.base);
            let base = base_of(first);
            let end = rest.iter().position(|place| base_of(place) != base);
            let (run, after) = rest.split_at(end.unwrap_or(rest.len()));
            rest = after;
            if base.is_some() {
                self.pile_masked(layers, run, &mut pile);
                continue;
            }
            for place in run {
                let layer = &mut layers[self.order[*place]];
                if layer.is_blank() {
                    continue;
                }
                if let Some(holder) = layer.holder_mut() {
                    let before = holder.place_in_stack();
                    if before.is_none() {
                        holder.set_level(0);
                    }
                    let put = pile.put(holder.outermost(), before, *place);
                    holder.set_place_in_stack(Some(put));
                }
            }
        }
    }

    fn pile_masked(&mut self, layers: &mut [SceneLayer], places: &[usize], pile: &mut Pile<'_>) {
        let (part, outer) = (self.part_of(places[0], pile.side), pile.side);
        let Some(part) = part else {
            return;
        };
        let known = self.masks.entry(part.base.index());
        let mask = known.or_insert_with(MaskNodes::new);
        mask.is_used = true;
        mask.place = Some(pile.put(&mask.content, mask.place, places[0]));
        let nodes = [mask.shape.clone(), mask.content.clone()];
        let is_shape = |place: &usize| {
            let part = self.part_of(*place, outer);
            part.is_some_and(|part| part.is_shape)
        };
        let (shape, content): (Vec<usize>, Vec<usize>) = places.iter().copied().partition(is_shape);
        for (node, (side, is_shape)) in nodes.iter().zip([(shape, true), (content, false)]) {
            let part = Some(MaskPart { is_shape, ..part });
            self.pile_up(layers, &side, (node, part));
        }
    }

    pub(super) fn set_level_of_mask(&self, place: usize, level: usize) {
        let outermost = self.part_of(place, None);
        let mask = outermost.and_then(|part| self.masks.get(&part.base.index()));
        if let Some(mask) = mask {
            mask.content.setZPosition(level as f64);
        }
    }
}
