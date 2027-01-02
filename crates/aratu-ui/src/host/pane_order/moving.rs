//! Where the panes with no layer yet wait once the layers of others move. Those in a pane go along
//! with it, over the nearest of its layers that was under them, or under all of them. The others
//! stay between the panes.

use aratu_scene::{LayerId, Scene};
use rustc_hash::FxHashMap;

use super::{Host, Spot};

#[cfg(test)]
thread_local! {
    pub(crate) static ARRANGED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

impl Host {
    pub(crate) fn is_part_of(&self, inner: usize, pane: usize) -> bool {
        self.pane_among(inner, |outer| outer == pane).is_some()
    }

    pub(super) fn is_of_part(&self, layer: LayerId, pane: usize) -> bool {
        let owner = self.panes.of_layer.get(layer);
        owner.is_some_and(|owner| self.is_part_of(owner, pane))
    }

    pub(super) fn pane_among(&self, inner: usize, is_one: impl Fn(usize) -> bool) -> Option<usize> {
        let outward = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        std::iter::successors(Some(inner), outward).find(|pane| is_one(*pane))
    }

    // Returns the ones that wait under all the layers of their pane.
    fn gather_waiting(
        &mut self,
        scene: &Scene,
        moved: &FxHashMap<usize, Vec<LayerId>>,
    ) -> FxHashMap<usize, Vec<usize>> {
        let mover = |inner: usize| self.pane_among(inner, |pane| moved.contains_key(&pane));
        let mut strays = Vec::new();
        for (on, waiting) in &self.panes.waiting.0 {
            let of_layer = on.and_then(|on| mover(self.panes.of_layer.get(on)?));
            for (at, inner) in waiting.iter().enumerate() {
                let own = mover(*inner).filter(|own| Some(*own) != of_layer);
                strays.extend(own.map(|own| (*on, at, *inner, own)));
            }
        }
        let mut lowest: FxHashMap<usize, Vec<usize>> = FxHashMap::default();
        if strays.is_empty() {
            return lowest;
        }
        let order = scene.order().iter().enumerate();
        let height: FxHashMap<LayerId, usize> = order.map(|(at, layer)| (*layer, at)).collect();
        strays.sort_unstable_by_key(|(on, at, ..)| (on.map(|on| height[&on]), *at));
        for (on, _, inner, own) in strays {
            self.stop_waiting(inner);
            let is_under = |layer: &&LayerId| on.is_some_and(|on| height[*layer] < height[&on]);
            match moved[&own].iter().rfind(is_under) {
                Some(layer) => self.wait_on(vec![inner], Some(*layer)),
                None => lowest.entry(own).or_default().push(inner),
            }
        }
        lowest
    }

    pub(crate) fn raise_in(&mut self, scene: &mut Scene, pane: usize, around: usize) {
        let is_other = |layer: &&LayerId| {
            let owner = self.panes.of_layer.get(**layer);
            let is_there = owner.is_some_and(|owner| self.is_inside(owner, around));
            is_there && !self.is_of_part(**layer, pane) && !self.is_thumb(**layer)
        };
        let top = scene.order().iter().rev().find(is_other);
        let top = *top.expect("the pane around has a layer");
        self.move_layers(scene, pane, |host| {
            host.spot_after_those_in(around, Some(top))
        });
    }

    pub(crate) fn put_right_over(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        place: (LayerId, Option<usize>),
    ) {
        let around = self.panes[pane].parent;
        self.move_layers(scene, pane, |host| host.spot_right_over(around, place));
    }

    fn move_layers(&mut self, scene: &mut Scene, pane: usize, to: impl Fn(&Self) -> Spot) {
        let is_inside = |layer: &LayerId| self.is_of_part(*layer, pane);
        let layers = scene.order().iter().copied().filter(is_inside);
        let moved = FxHashMap::from_iter([(pane, layers.collect::<Vec<_>>())]);
        let lowest = self.gather_waiting(scene, &moved).remove(&pane);
        let layers = &moved[&pane];
        self.leave_others(scene, pane, layers);
        if let Some(last) = layers.last() {
            let spot = to(self);
            let over = self.panes.waiting.take_after(spot);
            if let Some(under) = spot.on {
                scene.raise(layers, under);
            }
            self.wait_on(over, Some(*last));
        }
        let Spot { on, after } = to(self);
        for (at, inner) in lowest.into_iter().flatten().enumerate() {
            let after = after + at;
            self.wait_at(inner, Spot { on, after });
        }
    }

    fn leave_others(&mut self, scene: &Scene, pane: usize, layers: &[LayerId]) {
        let mut under = None;
        for layer in scene.order() {
            if !layers.contains(layer) {
                under = Some(*layer);
            } else if let Some(waiting) = self.panes.waiting.0.remove(&Some(*layer)) {
                let is_inside = |inner: &usize| self.is_part_of(*inner, pane);
                let (inside, others) = waiting.into_iter().partition(is_inside);
                self.wait_on(inside, Some(*layer));
                self.wait_on(others, under);
            }
        }
    }

    pub(crate) fn arrange_layers(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        groups: &[Vec<LayerId>],
    ) {
        #[cfg(test)]
        ARRANGED.set(ARRANGED.get() + 1);
        let mut inside = self.layers_by_pane(scene, pane);
        let lowest = self.gather_waiting(scene, &inside);
        let between = self.take_waiting_between(scene, pane, groups);
        scene.arrange(groups);
        for (group, waiting) in groups.iter().zip(between) {
            self.wait_on(waiting, group.last().copied());
        }
        for (own, waiting) in lowest {
            let first = inside.remove(&own).map(|layers| layers[0]);
            let mut order = scene.order().iter();
            let at = order.position(|layer| Some(*layer) == first).unwrap_or(0);
            self.wait_on(waiting, at.checked_sub(1).map(|under| scene.order()[under]));
        }
    }

    // Returns what waits right over each group and is not in it, from the lowest up.
    fn take_waiting_between(
        &mut self,
        scene: &Scene,
        pane: usize,
        groups: &[Vec<LayerId>],
    ) -> Vec<Vec<usize>> {
        let of_group = |(at, group): (usize, &Vec<LayerId>)| {
            let layers = group.iter().copied();
            layers.map(move |layer| (layer, at)).collect::<Vec<_>>()
        };
        let group_of: FxHashMap<LayerId, usize> =
            groups.iter().enumerate().flat_map(of_group).collect();
        let (mut heights, mut between) = (FxHashMap::default(), vec![Vec::new(); groups.len()]);
        for layer in scene.order() {
            let Some(group) = group_of.get(layer) else {
                continue;
            };
            let next = heights.len();
            let height = *heights.entry(*group).or_insert(next);
            let Some(waiting) = self.panes.waiting.0.remove(&Some(*layer)) else {
                continue;
            };
            let owner = self.panes.of_layer.get(*layer);
            let is_child = |inner: usize| inner != pane && self.panes[inner].parent == pane;
            let own = owner.and_then(|owner| self.pane_among(owner, is_child));
            let is_own = |inner: &usize| own.is_some_and(|own| self.is_part_of(*inner, own));
            let (inside, others): (Vec<_>, Vec<_>) = waiting.into_iter().partition(is_own);
            self.wait_on(inside, Some(*layer));
            between[height].extend(others);
        }
        between
    }
}
