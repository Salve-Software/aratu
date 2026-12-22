//! The native views of the screen, each in a layer of its own.

use aratu_scene::{Corners, Hit, HitArea, LayerId, QuadId, QuadStyle, Rect, Scene};
use aratu_shell::NativeView;
use rustc_hash::FxHashMap;

use super::placing::snap;
use super::{Host, with};

struct Guest {
    number: u32,
    layer: LayerId,
    place: QuadId,
}

#[derive(Default)]
pub(super) struct Guests {
    by_node: FxHashMap<usize, Guest>,
    free: Vec<u32>,
    numbered: u32,
    news: Vec<(u32, Option<NativeView>)>,
}

impl Guests {
    pub(super) fn number(&self, node: usize) -> Option<u32> {
        self.by_node.get(&node).map(|guest| guest.number)
    }
}

impl Host {
    pub(super) fn add_guest(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        view: NativeView,
        (radius, corners): (f32, Corners),
    ) {
        let layer = self.layer_for(scene, pane);
        let style = QuadStyle::default().radius(radius).corners(corners);
        let place = self.insert_quad(scene, layer, node, style);
        let guests = &mut self.guests;
        let number = guests.free.pop().unwrap_or(guests.numbered);
        guests.numbered = guests.numbered.max(number + 1);
        guests.news.push((number, Some(view)));
        let guest = Guest {
            number,
            layer,
            place,
        };
        guests.by_node.insert(node, guest);
        scene[layer].set_guest(Some((number, place)));
        self.panes[pane].sealed = true;
    }

    pub(super) fn place_guest(&self, scene: &mut Scene, node: usize, scale: f32) {
        let Some(guest) = self.guests.by_node.get(&node) else {
            return;
        };
        let [left, top, right, bottom] = self.nodes.tree.style(node).padding;
        let frame = self.nodes.frames[node];
        let (w, h) = (frame.w - left - right, frame.h - top - bottom);
        let content = Rect::new(frame.x + left, frame.y + top, w.max(0.0), h.max(0.0));
        let quads = &mut scene[guest.layer].quads;
        quads.set_rect(guest.place, snap(content, scale));
    }

    pub(super) fn remove_guest(&mut self, scene: &mut Scene, node: usize) {
        let guests = &mut self.guests;
        let Some(guest) = guests.by_node.remove(&node) else {
            return;
        };
        guests.news.push((guest.number, None));
        guests.free.push(guest.number);
        self.boxes.by_quad.remove(&(guest.layer, guest.place));
        let layer = &mut scene[guest.layer];
        if layer.quads.remove(guest.place).is_some() {
            layer.set_guest(None);
        }
        self.leave_layer(scene, guest.layer);
    }

    pub(super) fn guest_news(&mut self) -> Vec<(u32, Option<NativeView>)> {
        std::mem::take(&mut self.guests.news)
    }

    fn pane_at_rest(&self, scene: &Scene, guest: &Guest) -> Option<usize> {
        let pane = *self.panes.of_layer.get(&guest.layer)?;
        let around = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        let mut around = std::iter::successors(Some(pane), around);
        let goes =
            scene[guest.layer].track().is_some() || around.any(|pane| self.has_inertia(pane));
        (!goes).then_some(pane)
    }

    pub(super) fn guest_at(&self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        let hit = scene.hit_test(x, y)?;
        let node = self.boxes.by_quad.get(&(hit.layer, hit.quad))?;
        let guest = self.guests.by_node.get(node);
        let guest = guest.filter(|guest| guest.place == hit.quad)?;
        let pane = self.pane_at_rest(scene, guest)?;
        let [x, y] = self.to_content(pane, [x, y])?;
        let corner = scene[hit.layer].quads.rect(hit.quad)?;
        Some((guest.number, [x - corner.x, y - corner.y]))
    }

    pub(super) fn guest_reaches(&self, scene: &Scene) -> Vec<(u32, HitArea)> {
        let reach = |guest: &Guest| {
            self.pane_at_rest(scene, guest)?;
            let (layer, quad) = (guest.layer, guest.place);
            Some((guest.number, scene.hit_area(Hit { layer, quad })?))
        };
        let mut reaches: Vec<_> = self.guests.by_node.values().filter_map(reach).collect();
        reaches.sort_unstable_by_key(|(number, _)| *number);
        reaches
    }
}

pub(crate) fn guest_news() -> Vec<(u32, Option<NativeView>)> {
    with(Host::guest_news)
}

pub(crate) fn guest_at(scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
    with(|host| host.guest_at(scene, x, y))
}

pub(crate) fn guest_reaches(scene: &Scene) -> Vec<(u32, HitArea)> {
    with(|host| host.guest_reaches(scene))
}
