//! Elements as they become nodes, and as they stop being.

use std::rc::Rc;

use aratu_scene::Scene;

use super::bindings::{Binding, Motion, bind};
use super::boxes::Look;
use super::elastic::Elastic;
use super::panes::Turn;
use super::regions::{Keyed, Region};
use super::{Host, with};
use crate::element::Element;
use crate::element::fillings::Filling;
use crate::element::handlers::Handlers;
use crate::element::lists::ScrollSpec;
use crate::element::motion::MotionSpec;
use crate::element::props::Prop;

impl Host {
    /// Makes nodes of an element and of the ones in it, in a pane; gives the element's.
    pub(super) fn add(
        &mut self,
        scene: &mut Scene,
        mut pane: usize,
        mut element: Element,
        parent: Option<usize>,
        bindings: &mut Vec<Binding>,
    ) -> usize {
        let field = element.take_field();
        let shift = element.take_shift();
        let is_hit = field.is_some() || element.is_hit();
        let look = Look::take(&mut element, is_hit);
        let node = self.alloc(look.style);
        self.nodes.noted[node] = field.is_some() || look.has_trim() || element.is_noted();
        self.nodes
            .tree
            .insert(node, element.layout, element.text.is_some());
        if let Some(parent) = parent {
            self.nodes.tree.append(parent, node);
        }
        if element.overlay {
            pane = self.overlay_of(scene, pane);
        }
        if let Some(motion) = element.motion.take() {
            pane = self.add_motion(scene, pane, node, *motion, bindings);
        }
        if let Some(shift) = shift {
            self.add_shift(node, shift);
        }
        self.add_look(scene, pane, node, look, bindings);
        if let Some(handlers) = element.handlers.take() {
            self.add_handlers(node, *handlers);
        }
        if let Some(access) = element.access.take() {
            self.reading.specs.insert(node, *access);
        }
        match element.filling.take().map(|filling| *filling) {
            Some(Filling::Picture(spec)) => {
                self.add_picture(scene, (pane, node), spec, element.round, bindings);
            }
            Some(Filling::Guest(view)) => self.add_guest(scene, pane, node, view, element.round),
            None => {}
        }
        let restyles = element.restyles.drain(..);
        bindings.extend(restyles.map(|restyle| Binding::Layout(node, restyle)));
        match element.text.take() {
            Some(spec) => self.add_label(scene, pane, node, spec, bindings),
            None => self.add_inside(scene, pane, node, element, bindings),
        }
        if let Some(spec) = field {
            self.add_field(node, *spec, bindings);
        }
        node
    }

    /// Mounts what is in an element: its children, in a pane of their own if they scroll or if they
    /// come and leave.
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
            region,
            keyed,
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
            self.panes[inside].region = Some(Box::new(Region::new(node, region.build)));
            bindings.push(Binding::Shown(inside, region.when));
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
        if let Some(keyed) = keyed {
            let fixed = self.nodes.tree.children(node).collect();
            self.panes[inside].keyed = Some(Box::new(Keyed::new(node, fixed)));
            bindings.push(Binding::Each(inside, keyed.list));
        }
    }

    /// Has a pane that was just opened scroll as an element says.
    fn set_scroll(&mut self, pane: usize, spec: &ScrollSpec, bindings: &mut Vec<Binding>) {
        let inside = &mut self.panes[pane];
        inside.axis = spec.axis;
        inside.culls &= spec.rows.is_none();
        inside.elastic = spec.elastic.then(Elastic::default);
        inside.paged = spec.paged;
        inside.position = spec.position;
        let position = spec.position.map(|to| Binding::Position(pane, to));
        bindings.extend(position);
    }

    /// Has a node move with no layout as `spec` says; gives the pane that it is in.
    fn add_motion(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        spec: MotionSpec,
        bindings: &mut Vec<Binding>,
    ) -> usize {
        if let Some(passage) = spec.passage {
            self.passing.passages.insert(node, passage);
        }
        let turned = spec.scale.is_some() || spec.rotation.is_some() || spec.slide.is_some();
        let stays = !turned && spec.offset.is_none() && spec.opacity.is_none();
        if stays && spec.passage.is_none() {
            return pane;
        }
        let own = self.open_pane(scene, None, pane);
        self.panes.moved[node] = Some(own);
        if turned {
            self.panes[own].turn = Some(Turn {
                node,
                scale: 1.0,
                radians: 0.0,
                slide: [0.0, 0.0],
            });
        }
        let mut motion = Motion::default();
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
            motion.stretch = Some(Box::new(move || by.map(|side| side.get())));
        }
        if !motion.is_empty() {
            bindings.push(Binding::Motion(own, Rc::new(motion)));
        }
        own
    }

    fn add_handlers(&mut self, node: usize, handlers: Handlers) {
        if let Some(tap) = handlers.tap {
            self.listeners.taps.insert(node, tap);
        }
        if let Some(press) = handlers.press {
            self.listeners.presses.insert(node, press);
        }
        if let Some(hold) = handlers.long_press {
            self.listeners.holds.insert(node, hold);
        }
        if let Some(double) = handlers.double_tap {
            self.listeners.doubles.insert(node, double);
        }
        if let Some(step) = handlers.step {
            self.listeners.steps.insert(node, step);
        }
        if let Some(pan) = handlers.pan {
            self.listeners.pans.insert(node, pan);
        }
        if let Some(pinch) = handlers.pinch {
            self.listeners.pinches.insert(node, pinch);
        }
    }

    /// Takes a node and everything under it out of the layout, the scene and the host.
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
                self.forget(scene, node);
            }
            if let Some(layer) = layer {
                self.leave_layer(scene, layer);
            }
            self.remove_label(scene, node);
            self.free(node);
        }
        self.due.layout = true;
    }

    /// Drops what few nodes have, of one that has some of it.
    fn forget(&mut self, scene: &mut Scene, node: usize) {
        self.remove_trim(scene, node);
        self.remove_field(scene, node);
        self.remove_guest(scene, node);
        self.reading.specs.remove(&node);
        self.listeners.taps.remove(&node);
        self.listeners.presses.remove(&node);
        self.listeners.links.remove(&node);
        self.listeners.holds.remove(&node);
        self.listeners.doubles.remove(&node);
        self.listeners.steps.remove(&node);
        self.listeners.pans.remove(&node);
        self.listeners.pinches.remove(&node);
        self.passing.shifts.remove(&node);
        self.passing.passages.remove(&node);
    }
}

pub(crate) fn mount(scene: &mut Scene, root: Element) {
    let bindings = with(|host| {
        let mut bindings = Vec::new();
        let (font, waker) = (host.labels.font, host.pictures.waker.take());
        *host = Host::default();
        (host.labels.font, host.pictures.waker) = (font, waker);
        host.open_pane(scene, None, 0);
        host.due.layout = true;
        host.add(scene, 0, root, None, &mut bindings);
        bindings
    });
    bind(bindings);
}

/// Forgets everything that was mounted.
pub(crate) fn reset() {
    with(|host| *host = Host::default());
}
