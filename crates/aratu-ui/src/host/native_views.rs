//! The native views of the screen, each in a layer of its own.

use aratu_scene::{
    Hit, HitArea, LayerId, Material, MaterialKind, QuadId, QuadStyle, Rect, Rgba, Scene,
};
use aratu_shell::{NativeView, view_of_material};
use rustc_hash::FxHashMap;

use super::bindings::Binding;
use super::by_node::take_of;
use super::few::sort_few;
use super::flush::snap_from;
use super::nodes::NodeRef;
use super::panes::Seal;
use super::reveal::Reveal;
use super::{Host, read, with};
use crate::clock;
use crate::element::media::MaterialSpec;

// What a material is a color of, where nothing may shine through.
#[derive(Clone, Copy, PartialEq)]
pub(super) struct Ground {
    pub(super) described: Rgba,
    pub(super) window: Rgba,
}

struct MountedMaterial {
    shown: Material,
    ground: Option<Ground>,
    filled_by_hand: Option<Rgba>,
}

impl MountedMaterial {
    fn cover(&self) -> Option<Rgba> {
        let ground = self.ground?;
        let own = self.filled_by_hand.unwrap_or(ground.described);
        let own = Some(own).filter(|own| own.0[3] > 0).or(self.shown.tint);
        Some(own.map_or(ground.window, |own| own.over(ground.window)))
    }
}

struct MountedView {
    number: u32,
    layer: LayerId,
    quad: QuadId,
    material: Option<Box<MountedMaterial>>,
}

impl MountedView {
    fn cover(&self) -> Option<Rgba> {
        self.material.as_ref()?.cover()
    }

    fn is_interactive(&self) -> bool {
        let is_interactive = |material: &MountedMaterial| {
            let is_glass = matches!(
                material.shown.kind,
                MaterialKind::Glass | MaterialKind::ClearGlass
            );
            is_glass && material.shown.is_interactive
        };
        self.material.as_deref().is_some_and(is_interactive) && self.cover().is_none()
    }

    fn shown(&self) -> Option<(u32, QuadId)> {
        let is_covered = self.cover().is_some();
        (!is_covered).then_some((self.number, self.quad))
    }
}

#[derive(Default)]
pub(super) struct NativeViews {
    by_node: FxHashMap<usize, MountedView>,
    free_numbers: Vec<u32>,
    next_number: u32,
    pub(super) changes: Vec<(u32, Option<NativeView>)>,
    written_in: Option<(NodeRef, Rect)>,
}

impl NativeViews {
    pub(super) fn number(&self, node: usize) -> Option<u32> {
        let view = self.by_node.get(&node)?;
        view.material.is_none().then_some(view.number)
    }

    pub(super) fn is_material(&self, node: usize) -> bool {
        let view = self.by_node.get(&node);
        view.is_some_and(|view| view.material.is_some())
    }

    pub(super) fn layer_of_material(&self, node: usize) -> Option<LayerId> {
        let view = self.by_node.get(&node)?;
        view.material.is_some().then_some(view.layer)
    }

    pub(super) fn layer_of(&self, node: usize) -> Option<LayerId> {
        self.by_node.get(&node).map(|view| view.layer)
    }

    pub(super) fn has(&self, node: usize) -> bool {
        self.by_node.contains_key(&node)
    }

    pub(super) fn are_any_in(&self, layer: LayerId) -> bool {
        self.by_node.values().any(|view| view.layer == layer)
    }

    fn mount(&mut self, node: usize, view: NativeView, layer: LayerId, quad: QuadId) -> u32 {
        let number = self.free_numbers.pop().unwrap_or(self.next_number);
        self.next_number = self.next_number.max(number + 1);
        self.changes.push((number, Some(view)));
        let mounted = MountedView {
            number,
            layer,
            quad,
            material: None,
        };
        self.by_node.insert(node, mounted);
        number
    }

    fn unmount(&mut self, node: usize) -> Option<MountedView> {
        let view = take_of(&mut self.by_node, node)?;
        if view.shown().is_some() {
            self.changes.push((view.number, None));
        }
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
        spec: MaterialSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let (shown, read) = spec.material.split(Material::GLASS);
        let Some(view) = view_of_material(shown) else {
            return;
        };
        self.add_native_view(scene, pane, node, view);
        if let Some(view) = self.native_views.by_node.get_mut(&node) {
            view.material = Some(Box::new(MountedMaterial {
                shown,
                ground: None,
                filled_by_hand: None,
            }));
        }
        let read = read.unwrap_or_else(|| Box::new(move || shown));
        bindings.push(Binding::Material(node, read, spec.ground));
    }

    pub(super) fn change_material(
        &mut self,
        node: usize,
        spec: MaterialSpec,
        bindings: &mut Vec<Binding>,
    ) {
        let view = self.native_views.by_node.get_mut(&node);
        if let Some(material) = view.and_then(|view| view.material.as_mut()) {
            material.filled_by_hand = None;
        }
        bindings.push(Binding::Material(node, spec.material.reader(), spec.ground));
    }

    pub(super) fn set_material(&mut self, node: usize, now: Material, ground: Option<Ground>) {
        self.change_view_of_material(node, |material| {
            (material.shown, material.ground) = (now, ground);
        });
    }

    pub(super) fn fill_material(&mut self, node: usize, color: Rgba) {
        let fill = |material: &mut MountedMaterial| material.filled_by_hand = Some(color);
        self.change_view_of_material(node, fill);
    }

    // One that is covered by a color has no view of the system.
    fn change_view_of_material(&mut self, node: usize, change: impl FnOnce(&mut MountedMaterial)) {
        let views = &mut self.native_views;
        let view = views.by_node.get_mut(&node);
        let view = view.and_then(|view| Some((view.number, view.material.as_mut()?)));
        let Some((number, material)) = view else {
            return;
        };
        let before = (material.shown, material.cover());
        change(material);
        let now = (material.shown, material.cover());
        if now == before {
            return;
        }
        if now.1 != before.1 {
            self.boxes.changed_decorations.push(node);
        }
        let shown = match (now, before.1) {
            ((_, Some(_)), Some(_)) => return,
            ((_, Some(_)), None) => None,
            ((material, None), _) => view_of_material(material),
        };
        let is_known = |change: &(u32, Option<NativeView>)| change.0 == number;
        let waiting = views.changes.iter_mut().rfind(|change| is_known(change));
        match waiting.filter(|change| change.1.is_some() && shown.is_some()) {
            Some(waiting) => waiting.1 = shown,
            None => views.changes.push((number, shown)),
        }
    }

    pub(super) fn move_native_view(
        &mut self,
        scene: &mut Scene,
        node: usize,
        (pane, layer): (usize, LayerId),
    ) -> Option<LayerId> {
        let view = self.native_views.by_node.get(&node)?;
        let (from, quad) = (view.layer, view.quad);
        let (_, style) = scene[from].quads.remove(quad)?;
        scene[from].set_native_view(None);
        self.boxes.by_quad.remove((from, quad));
        let quad = self.insert_quad(scene, layer, node, style);
        self.panes[pane].seal = Seal::Closed;
        let view = self.native_views.by_node.get_mut(&node)?;
        (view.layer, view.quad) = (layer, quad);
        scene[layer].set_native_view(view.shown());
        Some(from)
    }

    // Over its own box and that of what it is in, which may have come later.
    pub(super) fn raise_native_view(&mut self, scene: &mut Scene, node: usize, layer: LayerId) {
        let under = self.quad_under(node, layer);
        let view = self.native_views.by_node.get(&node);
        let view = view.filter(|view| view.layer == layer && under > Some(view.quad));
        let Some(quad) = view.map(|view| view.quad) else {
            return;
        };
        let (rect, style) = scene[layer].quads.remove(quad).unwrap_or_default();
        self.boxes.by_quad.remove((layer, quad));
        let quad = self.insert_quad(scene, layer, node, style);
        scene[layer].quads.set_rect(quad, rect);
        if let Some(view) = self.native_views.by_node.get_mut(&node) {
            view.quad = quad;
            scene[layer].set_native_view(view.shown());
        }
    }

    pub(super) fn place_native_view(&self, scene: &mut Scene, node: usize, scale: f32) {
        let Some(view) = self.native_views.by_node.get(&node) else {
            return;
        };
        let mut frame = self.nodes.frames[node];
        if view.material.is_none() {
            let [left, top, w, h] = self.nodes.tree.content_rect(node);
            let content = Rect::new(frame.x + left, frame.y + top, w, h);
            frame = self.placed_in(Some(node), content);
        }
        let shown = snap_from(self.panes.corner_of(view.layer), frame, scale);
        let radii = self.radii_of(node);
        let (shown, style) = match view.cover() {
            None => (shown, QuadStyle::default().with_radii(radii)),
            Some(color) if self.boxes.has_edges(node) => {
                let (inside, radii) = self.inside_of_border(node, shown);
                (inside, QuadStyle::fill(color).with_radii(radii))
            }
            Some(color) => {
                let look = &self.boxes.styles[node];
                let style = QuadStyle::fill(color).with_radii(radii);
                (shown, style.border(look.border_width(), look.border_color))
            }
        };
        let layer = &mut scene[view.layer];
        layer.quads.set_rect(view.quad, shown);
        layer.quads.set_style(view.quad, style);
        layer.set_native_view(view.shown());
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
        let is_moving = scene[view.layer].track_by(clock::now).is_some()
            || ancestors.any(|pane| self.has_inertia(pane));
        (!is_moving).then_some(pane)
    }

    pub(super) fn native_view_at(&self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        let hit = self.hit_at(scene, x, y)?;
        let node = self.boxes.by_quad.get((hit.layer, hit.quad))?;
        let view = self.native_views.by_node.get(&node);
        let view = view.filter(|view| view.quad == hit.quad && view.material.is_none())?;
        Some((view.number, self.point_in_view(scene, view, [x, y])?))
    }

    pub(super) fn glass_at(&self, scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
        let hit = self.hit_at(scene, x, y)?;
        let node = self.boxes.by_quad.get((hit.layer, hit.quad))?;
        let around = self.ancestors(Some(node));
        let mut views = around.filter_map(|node| self.native_views.by_node.get(&node));
        let view = views.find(|view| view.is_interactive())?;
        Some((view.number, self.point_in_view(scene, view, [x, y])?))
    }

    fn point_in_view(&self, scene: &Scene, view: &MountedView, at: [f32; 2]) -> Option<[f32; 2]> {
        let pane = self.pane_at_rest(scene, view)?;
        let ([x, y], corner) = (self.to_content(pane, at)?, self.panes.corner(pane));
        let shown = scene[view.layer].quads.rect(view.quad)?;
        Some([x - corner[0] - shown.x, y - corner[1] - shown.y])
    }

    pub(super) fn native_view_hit_areas(&self, scene: &Scene) -> Vec<(u32, HitArea)> {
        let hit_area = |view: &MountedView| {
            self.pane_at_rest(scene, view)?;
            let (layer, quad) = (view.layer, view.quad);
            Some((view.number, self.hit_area(scene, Hit { layer, quad })?))
        };
        let views = self.native_views.by_node.values();
        let views = views.filter(|view| view.material.is_none());
        let mut areas: Vec<_> = views.filter_map(hit_area).collect();
        sort_few(&mut areas, |(one, _), (other, _)| one < other);
        areas
    }

    fn tints_of_materials(&self) -> Vec<(LayerId, QuadId, Rgba)> {
        let views = self.native_views.by_node.values();
        let tint = |view: &MountedView| {
            let tint = view.material.as_ref()?.shown.tint?;
            view.shown().map(|(_, quad)| (view.layer, quad, tint))
        };
        views.filter_map(tint).collect()
    }

    fn native_view_node(&self, number: u32) -> Option<(usize, &MountedView)> {
        let mut views = self.native_views.by_node.iter();
        let (node, view) = views.find(|(_, view)| view.number == number)?;
        Some((*node, view))
    }

    fn write_in(&mut self, number: u32, [x, y, width, height]: [f32; 4]) {
        let field = Rect::new(x, y, width, height);
        let view = self.native_view_node(number);
        let written_in = view.map(|(node, _)| (self.node_ref(node), field));
        if written_in != self.native_views.written_in {
            self.native_views.written_in = written_in;
            self.fields.revealing = Reveal::Field;
        }
    }

    pub(super) fn native_field(&self) -> Option<(usize, Rect)> {
        let (view, field) = self.native_views.written_in?;
        let node = self.is_alive(view).then_some(view.node)?;
        let frame = self.nodes.frames[node];
        let [left, top, width, _] = self.nodes.tree.content_rect(node);
        let corner = [frame.x + left, frame.y + top + field.y];
        Some((node, Rect::new(corner[0], corner[1], width, field.h)))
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

pub(crate) fn write_in(number: u32, frame: [f32; 4]) {
    with(|host| host.write_in(number, frame));
}

pub(crate) fn can_drag_around(number: u32, travel: [f32; 2]) -> bool {
    read(|host| host.can_drag_around(number, travel))
}

pub(crate) fn color_under(number: u32) -> Rgba {
    read(|host| host.color_under(number))
}

pub(crate) fn tints_of_materials() -> Vec<(LayerId, QuadId, Rgba)> {
    read(Host::tints_of_materials)
}

pub(crate) fn native_view_at(scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
    read(|host| host.native_view_at(scene, x, y))
}

pub(crate) fn glass_at(scene: &Scene, x: f32, y: f32) -> Option<(u32, [f32; 2])> {
    read(|host| host.glass_at(scene, x, y))
}

pub(crate) fn native_view_hit_areas(scene: &Scene) -> Vec<(u32, HitArea)> {
    read(|host| host.native_view_hit_areas(scene))
}
