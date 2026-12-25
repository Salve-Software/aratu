//! What is seen through masks. The shape of one is the first child of the element that has it, over
//! all of its box, and is painted in a pane of its own inside of that of the element.

use aratu_layout::{Axis, Length, Side, Style};
use aratu_scene::{Clip, LayerId, MaskPart, Masking, Rect, Scene};
use rustc_hash::FxHashMap;

use super::Host;
use super::panes::Pane;

#[derive(Default)]
pub(super) struct Masks {
    pane_of_shape: FxHashMap<usize, Option<usize>>,
    pub(super) are_due: bool,
}

pub(crate) fn style_of_shape() -> Style {
    let mut style = Style::new(Axis::Vertical);
    style.absolute = true;
    for side in [Side::Left, Side::Top, Side::Right, Side::Bottom] {
        style.set(side, Length::Points(0.0));
    }
    style
}

impl Masks {
    pub(super) fn are_any(&self) -> bool {
        !self.pane_of_shape.is_empty()
    }

    pub(super) fn holds(&self, node: usize) -> bool {
        !self.pane_of_shape.is_empty() && self.pane_of_shape.contains_key(&node)
    }

    pub(super) fn pane_of(&self, shape: usize) -> Option<usize> {
        if self.pane_of_shape.is_empty() {
            return None;
        }
        self.pane_of_shape.get(&shape).copied().flatten()
    }

    pub(super) fn forget(&mut self, node: usize) {
        if !self.pane_of_shape.is_empty() {
            self.pane_of_shape.remove(&node);
        }
    }
}

impl Pane {
    // Nothing of what is masked is seen past its box, and what is seen fades with the shape.
    pub(super) fn cut_along(&mut self, frame: Rect) {
        let [x, y] = self.origin;
        let seen = self.transform.bounds(frame.at(frame.x + x, frame.y + y));
        let seen = Clip::from(seen);
        self.clip = Some(self.clip.map_or(seen, |outer| seen.within(&outer)));
        if self.total_opacity > 0.0 {
            self.total_opacity = 1.0;
        }
    }
}

impl Host {
    pub(super) fn hold_shape(&mut self, shape: usize) {
        self.masks.pane_of_shape.insert(shape, None);
        self.nodes.tree.cover(shape);
    }

    pub(super) fn shape_in(&self, node: usize) -> Option<usize> {
        let first = self.nodes.tree.first_child(node);
        first.filter(|first| self.masks.holds(*first))
    }

    pub(super) fn pane_if_masked(
        &mut self,
        scene: &mut Scene,
        around: usize,
        node: usize,
    ) -> usize {
        let is_masked = self.masks.are_any() && self.shape_in(node).is_some();
        if is_masked && self.panes.moved.get(node).is_none() {
            self.open_pane_of(scene, node, around)
        } else {
            around
        }
    }

    // What comes next in the element goes on in its last layer: a shape covers nothing.
    pub(super) fn open_shape(&mut self, scene: &mut Scene, masked: usize, shape: usize) -> usize {
        let around = self.give_pane(scene, masked);
        let seal = self.panes[around].seal;
        let own = self.open_pane(scene, None, around);
        self.panes[around].seal = seal;
        self.panes[around].mask = Some(own);
        self.panes[own].shape = Some(shape);
        self.masks.pane_of_shape.insert(shape, Some(own));
        self.masks.are_due = true;
        self.first_layer(scene, own);
        own
    }

    pub(super) fn close_shape(&mut self, scene: &mut Scene, node: usize) {
        if let Some(own) = self.masks.pane_of(node) {
            let masked = self.panes[own].parent;
            self.panes[masked].mask.take_if(|mask| *mask == own);
            self.close_pane(scene, own);
            self.masks.are_due = true;
        }
    }

    pub(super) fn opacity_around(&self, pane: usize) -> f32 {
        let outer = &self.panes[self.panes[pane].parent];
        if self.panes[pane].shape.is_some() {
            self.panes[outer.parent].total_opacity * outer.shown_opacity()
        } else {
            outer.total_opacity
        }
    }

    fn mask_part_of(&self, pane: usize) -> Option<MaskPart> {
        let outward = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        let mut around = std::iter::successors(Some(pane), outward);
        around.find_map(|pane| {
            let is_shape = self.panes[pane].shape.is_some();
            let shape = if is_shape {
                pane
            } else {
                self.panes[pane].mask?
            };
            let base = self.panes[shape].layers.first?;
            Some(MaskPart { base, is_shape })
        })
    }

    fn masking_of(&self, layer: LayerId) -> Masking {
        let Some(pane) = self.panes.of_layer.get(layer) else {
            return Masking::default();
        };
        let within = self.mask_part_of(pane);
        let is_base = within.is_some_and(|part| part.base == layer);
        let masked = self.panes[pane].parent;
        let around = is_base.then(|| self.mask_part_of(self.panes[masked].parent));
        Masking {
            within,
            around: around.flatten(),
        }
    }

    pub(super) fn tell_masks(&mut self, scene: &mut Scene) {
        if !std::mem::take(&mut self.masks.are_due) {
            return;
        }
        for layer in scene.order().to_vec() {
            scene.set_masking(layer, self.masking_of(layer));
        }
    }
}
