//! The native views of the screen, each in a layer of its own.

use aratu_scene::{Hit, HitArea, LayerId, Material, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::{NativeView, view_of_material};
use rustc_hash::FxHashMap;

use super::bindings::Binding;
use super::flush::snap_from;
use super::panes::Seal;
use super::{Host, read};
use crate::clock;
use crate::element::props::Prop;

struct MountedView {
    number: u32,
    layer: LayerId,
    quad: QuadId,
    is_material: bool,
}

#[derive(Default)]
pub(super) struct NativeViews {
    by_node: FxHashMap<usize, MountedView>,
    free_numbers: Vec<u32>,
    next_number: u32,
    pub(super) changes: Vec<(u32, Option<NativeView>)>,
}

impl NativeViews {
    pub(super) fn number(&self, node: usize) -> Option<u32> {
        let view = self.by_node.get(&node)?;
        (!view.is_material).then_some(view.number)
    }

    pub(super) fn is_material(&self, node: usize) -> bool {
        self.by_node.get(&node).is_some_and(|view| view.is_material)
    }

    pub(super) fn layer_of_material(&self, node: usize) -> Option<LayerId> {
        let view = self.by_node.get(&node)?;
        view.is_material.then_some(view.layer)
    }

    pub(super) fn has(&self, node: usize) -> bool {
        self.by_node.contains_key(&node)
    }

    fn mount(&mut self, node: usize, view: NativeView, layer: LayerId, quad: QuadId) -> u32 {
        let number = self.free_numbers.pop().unwrap_or(self.next_number);
        self.next_number = self.next_number.max(number + 1);
        self.changes.push((number, Some(view)));
        let mounted = MountedView {
            number,
            layer,
            quad,
            is_material: false,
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

    pub(super) fn add_material(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        material: Prop<Material>,
        bindings: &mut Vec<Binding>,
    ) {
        let (shown, read) = material.split(Material::GLASS);
        let Some(view) = view_of_material(shown) else {
            return;
        };
        self.add_native_view(scene, pane, node, view);
        if let Some(view) = self.native_views.by_node.get_mut(&node) {
            view.is_material = true;
        }
        bindings.extend(read.map(|read| Binding::Material(node, read)));
    }

    pub(super) fn change_material(
        &mut self,
        node: usize,
        material: Prop<Material>,
        bindings: &mut Vec<Binding>,
    ) {
        match material {
            Prop::Fixed(material) => self.set_material(node, material),
            Prop::Reactive(read) => bindings.push(Binding::Material(node, read)),
        }
    }

    pub(super) fn set_material(&mut self, node: usize, material: Material) {
        let views = &mut self.native_views;
        let Some(view) = views.by_node.get(&node).filter(|view| view.is_material) else {
            return;
        };
        let number = view.number;
        let is_known = |change: &(u32, Option<NativeView>)| change.0 == number;
        let waiting = views.changes.iter_mut().rfind(|change| is_known(change));
        let change = view_of_material(material);
        match waiting.filter(|change| change.1.is_some()) {
            Some(waiting) => waiting.1 = change,
            None => views.changes.push((number, change)),
        }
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
        self.boxes.by_quad.remove((from, quad));
        let layer = self.layer_for(scene, pane);
        let quad = self.insert_quad(scene, layer, node, style);
        scene[layer].set_native_view(Some((number, quad)));
        self.panes[pane].seal = Seal::Closed;
        let view = self.native_views.by_node.get_mut(&node)?;
        (view.layer, view.quad) = (layer, quad);
        Some(from)
    }

    // Over its own box and that of what it is in, which may have come later.
    pub(super) fn raise_native_view(&mut self, scene: &mut Scene, node: usize, layer: LayerId) {
        let under = self.quad_under(node, layer);
        let view = self.native_views.by_node.get(&node);
        let view = view.filter(|view| view.layer == layer && under > Some(view.quad));
        let Some((number, quad)) = view.map(|view| (view.number, view.quad)) else {
            return;
        };
        let (rect, style) = scene[layer].quads.remove(quad).unwrap_or_default();
        self.boxes.by_quad.remove((layer, quad));
        let quad = self.insert_quad(scene, layer, node, style);
        scene[layer].quads.set_rect(quad, rect);
        scene[layer].set_native_view(Some((number, quad)));
        if let Some(view) = self.native_views.by_node.get_mut(&node) {
            view.quad = quad;
        }
    }

    pub(super) fn place_native_view(&self, scene: &mut Scene, node: usize, scale: f32) {
        let Some(view) = self.native_views.by_node.get(&node) else {
            return;
        };
        let mut frame = self.nodes.frames[node];
        if !view.is_material {
            let [left, top, w, h] = self.nodes.tree.content_rect(node);
            let content = Rect::new(frame.x + left, frame.y + top, w, h);
            frame = self.placed_in(Some(node), content);
        }
        let shown = snap_from(self.panes.corner_of(view.layer), frame, scale);
        let style = QuadStyle::default().with_radii(self.radii_of(node));
        let quads = &mut scene[view.layer].quads;
        quads.set_rect(view.quad, shown);
        quads.set_style(view.quad, style);
    }

    pub(super) fn remove_native_view(&mut self, scene: &mut Scene, node: usize) {
        let Some(view) = self.native_views.unmount(node) else {
            return;
        };
        self.boxes.by_quad.remove((view.layer, view.quad));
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
        let is_moving = track.is_some_and(|track| !track.is_over(clock::now()))
            || ancestors.any(|pane| self.has_inertia(pane));
        (!is_moving).then_some(pane)
    }

    pub(super) fn native_view_at(&self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        let hit = self.hit_at(scene, x, y)?;
        let node = self.boxes.by_quad.get((hit.layer, hit.quad))?;
        let view = self.native_views.by_node.get(&node);
        let view = view.filter(|view| view.quad == hit.quad && !view.is_material)?;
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
            Some((view.number, self.hit_area(scene, Hit { layer, quad })?))
        };
        let views = self.native_views.by_node.values();
        let views = views.filter(|view| !view.is_material);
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
    read(|host| host.can_drag_around(number, travel))
}

pub(crate) fn color_under(number: u32) -> Rgba {
    read(|host| host.color_under(number))
}

pub(crate) fn native_view_at(scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
    read(|host| host.native_view_at(scene, x, y))
}

pub(crate) fn native_view_hit_areas(scene: &Scene) -> Vec<(u32, HitArea)> {
    read(|host| host.native_view_hit_areas(scene))
}
