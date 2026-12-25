//! Which element each quad is of, for what is under a finger.

use aratu_scene::{LayerId, QuadId};

const NOBODY: u32 = u32::MAX;

#[derive(Clone, Copy)]
struct Owned {
    quad: QuadId,
    node: u32,
}

// By layer and slot, which is where a quad already has a place of its own.
#[derive(Default)]
pub(crate) struct QuadOwners(Vec<Vec<Owned>>);

impl QuadOwners {
    pub(crate) fn insert(&mut self, (layer, quad): (LayerId, QuadId), node: usize) {
        let (layer, slot) = (layer.index(), quad.index());
        if layer >= self.0.len() {
            self.0.resize_with(layer + 1, Vec::new);
        }
        let slots = &mut self.0[layer];
        let owned = Owned {
            quad,
            node: node as u32,
        };
        if slot > slots.len() {
            let nobody = Owned { quad, node: NOBODY };
            slots.resize(slot, nobody);
        }
        match slots.get_mut(slot) {
            Some(before) => *before = owned,
            None => slots.push(owned),
        }
    }

    pub(crate) fn get(&self, (layer, quad): (LayerId, QuadId)) -> Option<usize> {
        let owned = self.0.get(layer.index())?.get(quad.index())?;
        let is_there = owned.quad == quad && owned.node != NOBODY;
        is_there.then_some(owned.node as usize)
    }

    pub(crate) fn remove(&mut self, (layer, quad): (LayerId, QuadId)) -> Option<usize> {
        let node = self.get((layer, quad))?;
        self.0[layer.index()][quad.index()].node = NOBODY;
        Some(node)
    }

    pub(crate) fn give_back(&mut self) {
        for slots in &mut self.0 {
            let last = slots.iter().rposition(|owned| owned.node != NOBODY);
            slots.truncate(last.map_or(0, |last| last + 1));
            slots.shrink_to_fit();
        }
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::{QuadStyle, Rect, Scene};

    use super::*;

    #[test]
    fn a_quad_is_told_from_the_one_before_in_its_slot() {
        let mut scene = Scene::new();
        let [below, layer] = [(); 2].map(|()| scene.push_layer());
        let insert = |scene: &mut Scene| {
            let quads = &mut scene[layer].quads;
            quads.insert(Rect::default(), QuadStyle::default())
        };
        let [first, second] = [(); 2].map(|()| insert(&mut scene));
        let mut owners = QuadOwners::default();
        owners.insert((layer, second), 7);
        assert_eq!(owners.get((layer, first)), None);
        assert_eq!(owners.get((below, second)), None);
        assert_eq!(owners.get((layer, second)), Some(7));

        scene[layer].quads.remove(second);
        let third = insert(&mut scene);
        assert_eq!(third.index(), second.index());
        assert_eq!(owners.get((layer, third)), None);
        assert_eq!(owners.remove((layer, third)), None);
        assert_eq!(owners.remove((layer, second)), Some(7));
        assert_eq!(owners.remove((layer, second)), None);
    }
}
