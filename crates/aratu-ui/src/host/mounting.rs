//! Mounts and unmounts elements.

use std::rc::Rc;

use aratu_reactive::{Signal, owner};
use aratu_scene::Scene;

use super::bindings::{Binding, ReactiveMotion, bind};
use super::boxes::BoxLook;
use super::dynamic::{KeyedChildren, ShowRegion};
use super::elastic::Elastic;
use super::panes::{BoxTransform, Seal};
use super::{Host, with};
use crate::element::Element;
use crate::element::handlers::Handlers;
use crate::element::lists::{EachSpec, ScrollSpec};
use crate::element::media::Media;
use crate::element::motion::MotionSpec;
use crate::element::props::Prop;

const ROOT: usize = 0;

impl Host {
    pub(super) fn add(
        &mut self,
        scene: &mut Scene,
        mut pane: usize,
        mut element: Element,
        mut parent: Option<usize>,
        bindings: &mut Vec<Binding>,
    ) -> usize {
        let field = element.extract_field();
        let content = (element.floats && !element.is_over_app).then(|| element.content());
        let only_fades = content.is_none() && element.only_fades();
        let shift = element.take_layout_animation();
        let is_hit = field.is_some() || element.needs_hit_area();
        let look = BoxLook::take_from(&mut element, is_hit);
        let node = self.alloc(look.style);
        self.nodes.sources[node] = element.source;
        self.nodes.noted[node] =
            field.is_some() || look.has_decoration() || element.has_rare_properties();
        self.nodes
            .tree
            .insert(node, element.layout, element.text.is_some());
        if element.is_over_app {
            let root = self.overlay_root(scene);
            if let Some(owner) = parent.replace(root.node) {
                self.own_overlay(owner, node);
            }
            pane = root.pane;
        } else if content.is_some() {
            pane = self.overlay_pane(scene, pane);
        }
        let (around, seal) = (pane, self.panes[pane].seal);
        if let Some(parent) = parent {
            self.nodes.tree.append(parent, node);
        }
        if let Some(motion) = element.motion.take() {
            pane = self.add_motion(scene, pane, node, *motion, bindings);
        }
        if let Some(content) = content {
            pane = self.add_float(scene, node, [around, pane], content);
        }
        if let Some(shift) = shift {
            self.add_layout_animation(node, shift);
        }
        self.add_box_look(scene, pane, node, look, bindings);
        if let Some(handlers) = element.handlers.take() {
            self.add_handlers(node, *handlers);
        }
        if let Some(access) = element.access.take() {
            self.accessibility.specs.insert(node, *access);
        }
        match element.media.take().map(|filling| *filling) {
            Some(Media::Image(spec)) => {
                self.add_picture(scene, (pane, node), spec, element.rounding, bindings);
            }
            Some(Media::NativeView(view)) => {
                self.add_native_view(scene, pane, node, view, element.rounding);
            }
            None => {}
        }
        let restyles = element.layout_updates.drain(..);
        bindings.extend(restyles.map(|restyle| Binding::Layout(node, restyle)));
        match element.text.take() {
            Some(spec) => self.add_label(scene, pane, node, spec, bindings),
            None => self.add_inside(scene, pane, node, element, bindings),
        }
        if let Some(spec) = field {
            self.add_field(node, *spec, bindings);
        }
        if only_fades {
            self.panes[around].seal = seal.max(Seal::UnlessItSpreads);
        }
        node
    }

    fn add_inside(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        element: Element,
        bindings: &mut Vec<Binding>,
    ) {
        let Element {
            layout,
            scroll,
            show: region,
            each: keyed,
            children,
            ..
        } = element;
        let mut inside = pane;
        if scroll.is_some() || region.is_some() || keyed.is_some() {
            inside = self.open_pane(scene, scroll.is_some().then_some(node), pane);
            self.panes.of_node[node] = Some(inside);
        }
        if let Some(scroll) = &scroll {
            self.set_scroll(inside, scroll, bindings);
        } else if let Some(region) = region {
            self.panes[inside].region = Some(Box::new(ShowRegion::new(node, region.build)));
            bindings.push(Binding::Shown(inside, region.when));
        }
        if keyed.is_some() {
            self.panes[inside].keyed = Some(Box::new(KeyedChildren::new(node)));
        }
        for child in children {
            self.add(scene, inside, child, Some(node), bindings);
        }
        if let Some(scroll) = scroll {
            if let Some(rows) = scroll.rows {
                let gap = layout.gap.max(0.0);
                self.add_rows(scene, (inside, node), rows, gap, bindings);
            }
            if let Some(color) = scroll.indicator {
                self.add_indicator(scene, inside, color);
            }
        }
        if let Some(EachSpec { list }) = keyed {
            let fixed = self.nodes.tree.children(node).collect();
            if let Some(keyed) = &mut self.panes[inside].keyed {
                keyed.static_children = fixed;
            }
            bindings.push(Binding::Each(inside, list));
        }
    }

    fn set_scroll(&mut self, pane: usize, spec: &ScrollSpec, bindings: &mut Vec<Binding>) {
        let inside = &mut self.panes[pane];
        inside.axis = spec.axis;
        inside.only_clips = spec.only_clips;
        inside.culls &= spec.rows.is_none();
        inside.elastic = spec.elastic.then(Elastic::default);
        inside.paged = spec.paged;
        inside.position = spec.position;
        let position = spec.position.map(|to| Binding::Position(pane, to));
        bindings.extend(position);
    }

    fn add_motion(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        spec: MotionSpec,
        bindings: &mut Vec<Binding>,
    ) -> usize {
        if let Some(passage) = spec.transition {
            self.exits.transitions.insert(node, passage);
        }
        let turned = spec.scale.is_some() || spec.rotation.is_some() || spec.slide.is_some();
        let stays = !turned && spec.offset.is_none() && spec.opacity.is_none();
        if stays && spec.transition.is_none() {
            return pane;
        }
        let own = self.open_pane(scene, None, pane);
        self.panes.moved[node] = Some(own);
        self.panes[own].carried = Some(node);
        if turned {
            self.panes[own].transform_values = Some(BoxTransform {
                scale: 1.0,
                radians: 0.0,
                slide: [0.0, 0.0],
            });
        }
        let mut motion = ReactiveMotion::default();
        match spec.offset {
            Some(Prop::Fixed(by)) => self.panes[own].offset = by,
            Some(Prop::Reactive(by)) => motion.offset = Some(by),
            None => {}
        }
        match spec.opacity {
            Some(Prop::Fixed(opacity)) => self.panes[own].opacity = opacity,
            Some(Prop::Reactive(opacity)) => motion.opacity = Some(opacity),
            None => {}
        }
        match spec.scale {
            Some(Prop::Fixed(by)) => self.set_scale(own, by),
            Some(Prop::Reactive(by)) => motion.scale = Some(by),
            None => {}
        }
        match spec.rotation {
            Some(Prop::Fixed(radians)) => self.set_rotation(own, radians),
            Some(Prop::Reactive(radians)) => motion.rotation = Some(radians),
            None => {}
        }
        match spec.slide {
            Some(Prop::Fixed(by)) => self.set_slide(own, by),
            Some(Prop::Reactive(by)) => motion.slide = Some(by),
            None => {}
        }
        if let Some(by) = spec.stretch {
            motion.stretch = Some(Box::new(move || by.map(Signal::get)));
        }
        if !motion.is_empty() {
            bindings.push(Binding::Motion(own, Rc::new(motion)));
        }
        own
    }

    fn add_handlers(&mut self, node: usize, handlers: Handlers) {
        if let Some(tap) = handlers.tap {
            self.handlers.taps.insert(node, tap);
        }
        if let Some(press) = handlers.press {
            self.handlers.presses.insert(node, press);
        }
        if let Some(hold) = handlers.long_press {
            self.handlers.long_presses.insert(node, hold);
        }
        if let Some(double) = handlers.double_tap {
            self.handlers.double_taps.insert(node, double);
        }
        if let Some(step) = handlers.step {
            self.handlers.steps.insert(node, step);
        }
        if let Some(pan) = handlers.pan {
            self.handlers.pans.insert(node, pan);
        }
        if let Some(pinch) = handlers.pinch {
            self.handlers.pinches.insert(node, pinch);
        }
        if handlers.contains_drags {
            self.handlers.drag_containers.insert(node);
        }
        if let Some(reference) = handlers.reference {
            reference.set(self.node_ref(node));
        }
    }

    pub(super) fn remove(&mut self, scene: &mut Scene, root: usize) {
        self.nodes.tree.detach(root);
        let mut pending = vec![root];
        while let Some(node) = pending.pop() {
            pending.extend(self.nodes.tree.children(node));
            if let Some(pane) = self.panes.of_node[node].take() {
                self.close_pane(scene, pane);
            }
            if let Some(pane) = self.panes.moved[node].take() {
                self.close_pane(scene, pane);
            }
            let layer = self.remove_box(scene, node);
            self.remove_picture(scene, node);
            if std::mem::take(&mut self.nodes.noted[node]) {
                self.remove_rare(scene, node);
                pending.extend(self.take_overlays(node));
            }
            if let Some(layer) = layer {
                self.leave_layer(scene, layer);
            }
            self.remove_label(scene, node);
            self.free(node);
        }
        self.pending.layout = true;
    }

    fn clear(&mut self, scene: &mut Scene) {
        if !self.panes.all.is_empty() {
            self.remove(scene, ROOT);
        }
        let old = std::mem::take(self);
        self.labels.system = old.labels.system;
        self.labels.font = old.labels.font;
        self.pictures = old.pictures;
        self.pictures.of_node.clear();
        self.native_views = old.native_views;
        self.fields.revision = old.fields.revision;
        self.fields.keyboard_height = old.fields.keyboard_height;
        self.nodes.floor = old.nodes.generations.into_iter().max().unwrap_or(0);
        self.view = old.view;
    }

    fn remove_rare(&mut self, scene: &mut Scene, node: usize) {
        self.floats.remove(node);
        self.remove_decoration(scene, node);
        self.remove_field(scene, node);
        self.remove_native_view(scene, node);
        self.accessibility.specs.remove(&node);
        self.handlers.taps.remove(&node);
        self.handlers.presses.remove(&node);
        self.handlers.links.remove(&node);
        self.handlers.long_presses.remove(&node);
        self.handlers.double_taps.remove(&node);
        self.handlers.steps.remove(&node);
        self.handlers.pans.remove(&node);
        self.handlers.pinches.remove(&node);
        self.handlers.drag_containers.remove(&node);
        self.exits.layout_animations.remove(&node);
        self.exits.transitions.remove(&node);
    }
}

pub(crate) fn mount(scene: &mut Scene, root: Element) {
    with(|host| {
        let (font, waker) = (host.labels.font, host.pictures.waker.take());
        *host = Host::default();
        (host.labels.font, host.pictures.waker) = (font, waker);
    });
    mount_root(scene, root);
}

pub(crate) fn mount_root(scene: &mut Scene, root: Element) {
    let bindings = with(|host| {
        let mut bindings = Vec::new();
        host.open_pane(scene, None, 0);
        host.pending.layout = true;
        host.panes.mounting = owner();
        host.add(scene, ROOT, root, None, &mut bindings);
        host.panes.mounting = None;
        bindings
    });
    bind(bindings);
}

pub(crate) fn clear(scene: &mut Scene) {
    with(|host| host.clear(scene));
    for layer in scene.order().to_vec() {
        scene.remove_layer(layer);
    }
}

pub(crate) fn reset() {
    with(|host| *host = Host::default());
}
