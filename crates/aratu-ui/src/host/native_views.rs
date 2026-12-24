//! The native views of the screen, each in a layer of its own.

use aratu_scene::{Hit, HitArea, LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::NativeView;
use rustc_hash::FxHashMap;

use super::flush::snap_from;
use super::panes::Seal;
use super::{Host, with};
use crate::clock;

struct MountedView {
    number: u32,
    layer: LayerId,
    quad: QuadId,
}

#[derive(Default)]
pub(super) struct NativeViews {
    by_node: FxHashMap<usize, MountedView>,
    free_numbers: Vec<u32>,
    next_number: u32,
    changes: Vec<(u32, Option<NativeView>)>,
}

impl NativeViews {
    pub(super) fn number(&self, node: usize) -> Option<u32> {
        self.by_node.get(&node).map(|view| view.number)
    }

    fn mount(&mut self, node: usize, view: NativeView, layer: LayerId, quad: QuadId) -> u32 {
        let number = self.free_numbers.pop().unwrap_or(self.next_number);
        self.next_number = self.next_number.max(number + 1);
        self.changes.push((number, Some(view)));
        let mounted = MountedView {
            number,
            layer,
            quad,
        };
        self.by_node.insert(node, mounted);
        number
    }

    fn unmount(&mut self, node: usize) -> Option<MountedView> {
        let view = self.by_node.remove(&node)?;
        self.changes.push((view.number, None));
        self.free_numbers.push(view.number);
        Some(view)
    }
}

impl Host {
    pub(super) fn add_native_view(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        view: NativeView,
    ) {
        let layer = self.layer_for(scene, pane);
        let quad = self.insert_quad(scene, layer, node, QuadStyle::default());
        let number = self.native_views.mount(node, view, layer, quad);
        scene[layer].set_native_view(Some((number, quad)));
        self.panes[pane].seal = Seal::Closed;
    }

    pub(super) fn move_native_view(
        &mut self,
        scene: &mut Scene,
        node: usize,
        pane: usize,
    ) -> Option<LayerId> {
        let (from, quad, number) = {
            let view = self.native_views.by_node.get(&node)?;
            (view.layer, view.quad, view.number)
        };
        let (_, style) = scene[from].quads.remove(quad)?;
        scene[from].set_native_view(None);
        self.boxes.by_quad.remove(&(from, quad));
        let layer = self.layer_for(scene, pane);
        let quad = self.insert_quad(scene, layer, node, style);
        scene[layer].set_native_view(Some((number, quad)));
        self.panes[pane].seal = Seal::Closed;
        let view = self.native_views.by_node.get_mut(&node)?;
        (view.layer, view.quad) = (layer, quad);
        Some(from)
    }

    pub(super) fn place_native_view(&self, scene: &mut Scene, node: usize, scale: f32) {
        let Some(view) = self.native_views.by_node.get(&node) else {
            return;
        };
        let frame = self.nodes.frames[node];
        let [left, top, w, h] = self.nodes.tree.content_rect(node);
        let content = Rect::new(frame.x + left, frame.y + top, w, h);
        let content = snap_from(self.panes.corner_of(view.layer), content, scale);
        let look = &self.boxes.styles[node];
        let style = QuadStyle::default().radius(look.corner_radius());
        let quads = &mut scene[view.layer].quads;
        quads.set_rect(view.quad, content);
        quads.set_style(view.quad, style.corners(look.rounded()));
    }

    pub(super) fn remove_native_view(&mut self, scene: &mut Scene, node: usize) {
        let Some(view) = self.native_views.unmount(node) else {
            return;
        };
        self.boxes.by_quad.remove(&(view.layer, view.quad));
        let layer = &mut scene[view.layer];
        if layer.quads.remove(view.quad).is_some() {
            layer.set_native_view(None);
        }
        self.leave_layer(scene, view.layer);
    }

    pub(super) fn take_native_view_changes(&mut self) -> Vec<(u32, Option<NativeView>)> {
        std::mem::take(&mut self.native_views.changes)
    }

    fn pane_at_rest(&self, scene: &Scene, view: &MountedView) -> Option<usize> {
        let pane = self.panes.of_layer.get(view.layer)?;
        let parent = |pane: &usize| (*pane != 0).then(|| self.panes[*pane].parent);
        let mut ancestors = std::iter::successors(Some(pane), parent);
        let track = scene[view.layer].track();
        let is_moving = track.is_some_and(|track| clock::now() < track.end())
            || ancestors.any(|pane| self.has_inertia(pane));
        (!is_moving).then_some(pane)
    }

    pub(super) fn native_view_at(&self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        let hit = scene.hit_test(x, y)?;
        let node = self.boxes.by_quad.get(&(hit.layer, hit.quad))?;
        let view = self.native_views.by_node.get(node);
        let view = view.filter(|view| view.quad == hit.quad)?;
        let pane = self.pane_at_rest(scene, view)?;
        let ([x, y], corner) = (self.to_content(pane, [x, y])?, self.panes.corner(pane));
        let shown = scene[hit.layer].quads.rect(hit.quad)?;
        let inside = [x - corner[0] - shown.x, y - corner[1] - shown.y];
        Some((view.number, inside))
    }

    pub(super) fn native_view_hit_areas(&self, scene: &Scene) -> Vec<(u32, HitArea)> {
        let hit_area = |view: &MountedView| {
            self.pane_at_rest(scene, view)?;
            let (layer, quad) = (view.layer, view.quad);
            Some((view.number, scene.hit_area(Hit { layer, quad })?))
        };
        let views = self.native_views.by_node.values();
        let mut areas: Vec<_> = views.filter_map(hit_area).collect();
        areas.sort_unstable_by_key(|(number, _)| *number);
        areas
    }

    fn native_view_node(&self, number: u32) -> Option<(usize, &MountedView)> {
        let mut views = self.native_views.by_node.iter();
        let (node, view) = views.find(|(_, view)| view.number == number)?;
        Some((*node, view))
    }

    pub(super) fn can_drag_around(&self, number: u32, travel: [f32; 2]) -> bool {
        let view = self.native_view_node(number);
        view.is_some_and(|(node, view)| {
            let pane = self.panes.of_layer.get(view.layer);
            self.target_of_travel(Some(node), pane, travel).is_some()
        })
    }

    pub(super) fn color_under(&self, number: u32) -> Rgba {
        self.color_behind(self.native_view_node(number).map(|(node, _)| node))
    }
}

pub(crate) fn can_drag_around(number: u32, travel: [f32; 2]) -> bool {
    with(|host| host.can_drag_around(number, travel))
}

pub(crate) fn color_under(number: u32) -> Rgba {
    with(|host| host.color_under(number))
}

pub(crate) fn take_native_view_changes() -> Vec<(u32, Option<NativeView>)> {
    with(Host::take_native_view_changes)
}

pub(crate) fn native_view_at(scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
    with(|host| host.native_view_at(scene, x, y))
}

pub(crate) fn native_view_hit_areas(scene: &Scene) -> Vec<(u32, HitArea)> {
    with(|host| host.native_view_hit_areas(scene))
}
