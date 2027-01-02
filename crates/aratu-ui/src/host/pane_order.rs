//! Where the layers of a pane go among the others. A pane has none until something is painted in it.
//! Until then it waits right over the layer that was on top when it opened, and the layers of the
//! panes inside of it come right over that one too. What is put right over a layer later goes over
//! the panes that wait there in the same one of the panes around.

pub(super) mod before;
pub(super) mod moving;

use aratu_scene::{LayerId, Scene};
use rustc_hash::FxHashMap;

use super::Host;
use super::panes::Seal;

#[cfg(test)]
thread_local! {
    pub(super) static ASKED: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[derive(Clone, Copy)]
pub(super) struct Spot {
    on: Option<LayerId>,
    after: usize,
}

// The panes without a layer, by the one right under them, back to front.
#[derive(Default)]
pub(super) struct WaitingPanes(FxHashMap<Option<LayerId>, Vec<usize>>);

impl WaitingPanes {
    fn at(&self, on: Option<LayerId>) -> &[usize] {
        self.0.get(&on).map_or(&[], Vec::as_slice)
    }

    fn insert(&mut self, pane: usize, Spot { on, after }: Spot) {
        self.0.entry(on).or_default().insert(after, pane);
    }

    fn take_after(&mut self, Spot { on, after }: Spot) -> Vec<usize> {
        let waiting = self.0.get_mut(&on);
        waiting.map_or_else(Vec::new, |waiting| waiting.split_off(after))
    }

    fn remove(&mut self, pane: usize, on: Option<LayerId>) {
        let Some(waiting) = self.0.get_mut(&on) else {
            return;
        };
        if let Some(at) = waiting.iter().rposition(|other| *other == pane) {
            waiting.remove(at);
        }
        if waiting.is_empty() {
            self.0.remove(&on);
        }
    }
}

impl Host {
    pub(super) fn is_inside(&self, mut other: usize, pane: usize) -> bool {
        let overlay = self.panes[pane].overlay;
        while other != pane {
            let is_outermost = self.overlays.is_pane(other) || self.edits.aside.is_pane(other);
            if other == 0 || Some(other) == overlay || is_outermost {
                return false;
            }
            other = self.panes[other].parent;
        }
        true
    }

    pub(super) fn top_layer(&self, scene: &Scene, pane: usize) -> Option<LayerId> {
        let order = scene.order();
        let is_painted = self.panes[pane].waits_on.is_none();
        let from_above = is_painted.then(|| self.top_layer_from_above(order, pane));
        let top = from_above.flatten();
        top.or_else(|| self.top_layer_over_its_own(order, pane))
    }

    fn top_layer_from_above(&self, order: &[LayerId], pane: usize) -> Option<LayerId> {
        let mut twice_as_far = std::iter::successors(Some(1), |down| Some(down * 2));
        let is_inside = |down: &usize| self.is_content_of(pane, order[order.len() - down]);
        let down = twice_as_far.find(|down| *down > order.len() || is_inside(down))?;
        let at = order.len().checked_sub(down)?;
        self.last_content_in(&order[at..order.len() - down / 2], pane)
    }

    fn top_layer_over_its_own(&self, order: &[LayerId], pane: usize) -> Option<LayerId> {
        let own = self.panes[pane].layers.last();
        let on = self.panes[pane].waits_on.unwrap_or(own);
        let under = order.iter().rposition(|layer| Some(*layer) == on);
        let over = under.map_or(0, |under| under + 1);
        self.last_content_in(&order[over..], pane).or(own)
    }

    fn last_content_in(&self, layers: &[LayerId], pane: usize) -> Option<LayerId> {
        let end = layers.partition_point(|layer| self.is_content_of(pane, *layer));
        layers[..end].last().copied()
    }

    fn is_content_of(&self, pane: usize, layer: LayerId) -> bool {
        #[cfg(test)]
        ASKED.set(ASKED.get() + 1);
        let owner = self.panes.of_layer.get(layer);
        let is_thumb = self.panes[pane].has_thumb(layer);
        !is_thumb && owner.is_some_and(|owner| self.is_inside(owner, pane))
    }

    fn spot_after_those_in(&self, pane: usize, on: Option<LayerId>) -> Spot {
        let mut waiting = self.panes.waiting.at(on).iter();
        let last = waiting.rposition(|other| self.is_inside(*other, pane));
        let after = last.map_or(0, |last| last + 1);
        Spot { on, after }
    }

    pub(super) fn spot_over(&self, scene: &Scene, pane: usize) -> Spot {
        let waits_on = self.panes[pane].waits_on.flatten();
        self.spot_after_those_in(pane, self.top_layer(scene, pane).or(waits_on))
    }

    fn spot_right_over(&self, around: usize, (under, past): (LayerId, Option<usize>)) -> Spot {
        let is_child = |pane: usize| pane != around && self.panes[pane].parent == around;
        let owner = self.panes.of_layer.get(under);
        let own = owner.and_then(|owner| self.pane_among(owner, is_child));
        let is_part = |inner: usize, pane: Option<usize>| {
            pane.is_some_and(|pane| self.is_part_of(inner, pane))
        };
        let mut waiting = self.panes.waiting.at(Some(under)).iter();
        let last = waiting.rposition(|other| is_part(*other, own) || is_part(*other, past));
        Spot {
            on: Some(under),
            after: last.map_or(0, |last| last + 1),
        }
    }

    pub(super) fn spot_over_all(&self, scene: &Scene) -> Spot {
        let on = scene.order().last().copied();
        Spot {
            on,
            after: self.panes.waiting.at(on).len(),
        }
    }

    pub(super) fn wait_at(&mut self, pane: usize, spot: Spot) {
        self.panes.waiting.insert(pane, spot);
        self.panes[pane].waits_on = Some(spot.on);
    }

    fn wait_on(&mut self, panes: Vec<usize>, on: Option<LayerId>) {
        if panes.is_empty() {
            return;
        }
        for pane in &panes {
            self.panes[*pane].waits_on = Some(on);
        }
        self.panes.waiting.0.entry(on).or_default().extend(panes);
    }

    pub(super) fn is_painted_in(&self, pane: usize, layer: LayerId) -> bool {
        let is_own = self.panes.of_layer.get(layer) == Some(pane);
        let pane = &self.panes[pane];
        is_own && !(pane.has_thumb(layer) || pane.stretched_layers().contains(&Some(layer)))
    }

    fn is_thumb(&self, layer: LayerId) -> bool {
        let pane = self.panes.of_layer.get(layer);
        pane.is_some_and(|pane| self.panes[pane].has_thumb(layer))
    }

    pub(super) fn stop_waiting(&mut self, pane: usize) {
        if let Some(on) = self.panes[pane].waits_on.take() {
            self.panes.waiting.remove(pane, on);
        }
    }

    fn insert_layer_at(&mut self, scene: &mut Scene, spot: Spot) -> LayerId {
        let layer = scene.insert_layer(spot.on);
        let over = self.panes.waiting.take_after(spot);
        self.wait_on(over, Some(layer));
        layer
    }

    pub(super) fn insert_layer_over(&mut self, scene: &mut Scene, pane: usize) -> LayerId {
        let spot = self.spot_over(scene, pane);
        self.insert_layer_at(scene, spot)
    }

    // It goes under all that is in the pane, also if that was painted first.
    pub(super) fn first_layer(&mut self, scene: &mut Scene, pane: usize) -> LayerId {
        if let Some(layer) = self.panes[pane].layers.first {
            return layer;
        }
        let on = self.panes[pane].waits_on.flatten();
        let mut waiting = self.panes.waiting.at(on).iter();
        let at = waiting.position(|other| *other == pane);
        let after = at.map_or(0, |at| at + 1);
        let layer = self.insert_layer_at(scene, Spot { on, after });
        self.add_layer(layer, pane);
        layer
    }

    pub(super) fn lowest_layer(&mut self, scene: &mut Scene, pane: usize) -> LayerId {
        let first = self.first_layer(scene, pane);
        let under_all = self.panes[pane].stretched_layers();
        let is_inside = |layer: &LayerId| {
            let owner = self.panes.of_layer.get(*layer);
            let is_inside = owner.is_some_and(|owner| self.is_inside(owner, pane));
            is_inside && !under_all.contains(&Some(*layer))
        };
        let lowest = scene.order().iter().position(is_inside).unwrap_or(0);
        let on = lowest.checked_sub(1).map(|under| scene.order()[under]);
        let waiting = self.panes.waiting.at(on);
        let inside = (waiting.iter()).position(|other| self.is_inside(*other, pane));
        if scene.order()[lowest] == first && inside.is_none() {
            return first;
        }
        let after = inside.unwrap_or(waiting.len());
        let layer = self.insert_layer_at(scene, Spot { on, after });
        self.add_layer(layer, pane);
        self.panes[pane].layers.put_last_first();
        layer
    }

    pub(super) fn layer_right_over(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        under: LayerId,
    ) -> LayerId {
        let mut above = scene.order().iter().skip_while(|layer| **layer != under);
        let next = above.nth(1).copied();
        let is_own = |layer: &LayerId| self.panes.of_layer.get(*layer) == Some(pane);
        let is_free = self.panes.waiting.at(Some(under)).is_empty();
        let next = next.filter(|next| is_free && is_own(next));
        next.unwrap_or_else(|| self.new_layer_right_over(scene, pane, (under, None)))
    }

    pub(super) fn new_layer_right_over(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        place: (LayerId, Option<usize>),
    ) -> LayerId {
        let spot = self.spot_right_over(pane, place);
        let layer = self.insert_layer_at(scene, spot);
        self.add_layer(layer, pane);
        self.panes[pane].layers.put_last_after(place.0);
        layer
    }

    pub(super) fn remove_layer(&mut self, scene: &mut Scene, layer: LayerId) {
        if let Some(waiting) = self.panes.waiting.0.remove(&Some(layer)) {
            let mut order = scene.order().iter();
            let at = order.position(|other| *other == layer).unwrap_or(0);
            let under = at.checked_sub(1).map(|under| scene.order()[under]);
            self.wait_on(waiting, under);
        }
        self.panes.of_layer.remove(layer);
        scene.remove_layer(layer);
    }

    pub(super) fn wait_again(&mut self, scene: &mut Scene, pane: usize) {
        for layer in self.panes[pane].layers.take_extra() {
            self.remove_layer(scene, layer);
        }
        if let Some(first) = self.panes[pane].layers.first.take() {
            let waiting = self.panes.waiting.0.entry(Some(first)).or_default();
            waiting.insert(0, pane);
            self.panes[pane].waits_on = Some(Some(first));
            self.remove_layer(scene, first);
        }
        self.panes[pane].seal = Seal::Open;
    }
}
