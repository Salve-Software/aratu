//! The gesture handlers of the elements.

use aratu_scene::Scene;
use rustc_hash::{FxHashMap, FxHashSet};

use super::inner_drags::{InnerDragHandler, SharedDrag, share};
use super::listeners::TouchListener;
use super::pans::{Pan, PanHandler, PanSpec, PanTarget};
use super::targets::TapPosition;
use super::touched::HitTest;
use super::touches::{Touch, TouchHandler};
use crate::host::by_node::take_of;
use crate::host::links::Link;
use crate::host::nodes::NodeRef;
use crate::host::pinches::{Pinch, PinchHandler};
use crate::host::{Host, read, with};

pub(crate) type TapHandler = Box<dyn FnMut()>;

pub(crate) type PositionedTapHandler = Box<dyn FnMut(TapPosition)>;

pub(crate) type StepHandler = Box<dyn FnMut(bool)>;

pub(crate) type PressHandler = Box<dyn FnMut(bool)>;

pub(crate) struct NamedAction {
    pub(crate) name: Box<dyn Fn() -> String>,
    pub(crate) run: TapHandler,
}

#[derive(Default)]
pub(crate) struct GestureEvents {
    pub(crate) pressed: Option<NodeRef>,
    pub(crate) released: [Option<NodeRef>; 2],
    pub(crate) panned: [Option<(PanTarget, Pan)>; 2],
    pub(crate) shared: Option<SharedDrag>,
    pub(crate) pinched: Option<(NodeRef, Pinch)>,
    pub(crate) touched: Option<(NodeRef, Touch)>,
}

impl GestureEvents {
    pub(crate) fn of_finger(released: Option<NodeRef>, panned: Option<(PanTarget, Pan)>) -> Self {
        Self {
            released: [released, None],
            panned: [panned, None],
            ..Self::default()
        }
    }

    pub(crate) fn of_pinch(pinched: Option<(NodeRef, Pinch)>) -> Self {
        Self {
            pinched,
            ..Self::default()
        }
    }
}

#[derive(Default)]
pub(crate) struct GestureHandlers {
    pub(crate) taps: FxHashMap<usize, PositionedTapHandler>,
    pub(crate) presses: FxHashMap<usize, PressHandler>,
    pub(crate) presses_outside: FxHashMap<usize, TapHandler>,
    pub(crate) links: FxHashMap<usize, Vec<Link>>,
    pub(crate) long_presses: FxHashMap<usize, PositionedTapHandler>,
    pub(crate) double_taps: FxHashMap<usize, PositionedTapHandler>,
    pub(crate) steps: FxHashMap<usize, StepHandler>,
    pub(crate) named_actions: FxHashMap<usize, Vec<NamedAction>>,
    pub(crate) pans: FxHashMap<usize, PanSpec>,
    pub(crate) held_pans: FxHashMap<usize, PanHandler>,
    pub(crate) inner_drags: FxHashMap<usize, InnerDragHandler>,
    pub(crate) pinches: FxHashMap<usize, PinchHandler>,
    pub(crate) touches: FxHashMap<usize, TouchHandler>,
    pub(crate) listeners: FxHashMap<usize, TouchListener>,
    pub(crate) drag_containers: FxHashSet<usize>,
    pub(crate) hit_tests: FxHashMap<usize, HitTest>,
}

impl GestureHandlers {
    pub(crate) fn forget_gestures(&mut self, node: usize) {
        take_of(&mut self.taps, node);
        take_of(&mut self.long_presses, node);
        take_of(&mut self.double_taps, node);
        take_of(&mut self.pans, node);
        take_of(&mut self.held_pans, node);
        take_of(&mut self.inner_drags, node);
        take_of(&mut self.pinches, node);
        take_of(&mut self.touches, node);
        take_of(&mut self.listeners, node);
    }

    pub(super) fn takes_gestures(&self, node: usize) -> bool {
        self.taps.contains_key(&node)
            || self.presses.contains_key(&node)
            || self.long_presses.contains_key(&node)
            || self.double_taps.contains_key(&node)
            || self.pans.contains_key(&node)
            || self.held_pans.contains_key(&node)
            || self.pinches.contains_key(&node)
    }

    pub(super) fn hear_fingers(&self, node: usize) -> bool {
        self.takes_gestures(node)
            || self.touches.contains_key(&node)
            || self.listeners.contains_key(&node)
            || self.links.contains_key(&node)
    }
}

pub(crate) fn call<H>(
    target: NodeRef,
    handlers: fn(&mut Host) -> &mut FxHashMap<usize, H>,
    run: impl FnOnce(&mut H),
) {
    let handler = with(|host| {
        if host.is_alive(target) {
            handlers(host).remove(&target.node)
        } else {
            None
        }
    });
    let Some(mut handler) = handler else { return };
    run(&mut handler);
    with(|host| {
        if host.is_alive(target) {
            handlers(host).insert(target.node, handler);
        }
    });
}

pub(crate) fn tap(target: NodeRef) {
    let center = read(|host| host.center_of(target));
    call_tap(target, center);
}

pub(crate) fn tap_at(target: NodeRef, at: [f32; 2]) {
    let position = read(|host| host.tap_position(target, at));
    call_tap(target, position);
}

fn call_tap(target: NodeRef, position: Option<TapPosition>) {
    if let Some(position) = position {
        call(target, |host| &mut host.handlers.taps, |tap| tap(position));
    }
}

pub(crate) fn set_pressed(target: Option<NodeRef>, down: bool) {
    if let Some(target) = target {
        call(
            target,
            |host| &mut host.handlers.presses,
            |press| press(down),
        );
    }
}

pub(crate) fn press_outside(scene: &Scene, at: [f32; 2]) {
    let waiting = read(|host| {
        let waiting = &host.handlers.presses_outside;
        if waiting.is_empty() {
            return Vec::new();
        }
        let hit = host.node_at(scene, at[0], at[1]);
        let around: FxHashSet<usize> = host.ancestors(hit).collect();
        let mut outside: Vec<usize> = waiting.keys().copied().collect();
        outside.retain(|node| !around.contains(node) && host.is_attached(*node));
        outside.sort_unstable();
        outside
            .into_iter()
            .map(|node| host.node_ref(node))
            .collect()
    });
    for target in waiting {
        call(
            target,
            |host| &mut host.handlers.presses_outside,
            |handler| handler(),
        );
    }
}

pub(crate) fn dispatch(events: GestureEvents) {
    if let Some((target, touch)) = events.touched {
        call(
            target,
            |host| &mut host.handlers.touches,
            |handler| handler(touch),
        );
    }
    for released in events.released {
        set_pressed(released, false);
    }
    set_pressed(events.pressed, true);
    for (PanTarget { element, was_held }, pan) in events.panned.into_iter().flatten() {
        if was_held {
            call(
                element,
                |host| &mut host.handlers.held_pans,
                |handler| handler(pan),
            );
        } else {
            call(
                element,
                |host| &mut host.handlers.pans,
                |spec| (spec.handler)(pan),
            );
        }
    }
    if let Some(drag) = &events.shared {
        share(drag);
    }
    if let Some((target, pinch)) = events.pinched {
        call(
            target,
            |host| &mut host.handlers.pinches,
            |handler| handler(pinch),
        );
    }
}

pub(crate) fn tappable_at(scene: &Scene, x: f32, y: f32) -> Option<NodeRef> {
    read(|host| {
        let hit = host.node_at(scene, x, y);
        let hit = hit.filter(|hit| !host.takes_no_fingers(*hit))?;
        host.handler_node(hit, &host.handlers.taps)
    })
}

impl Host {
    pub(crate) fn handler_node<H>(
        &self,
        mut node: usize,
        handlers: &FxHashMap<usize, H>,
    ) -> Option<NodeRef> {
        loop {
            if handlers.contains_key(&node) {
                return Some(self.node_ref(node));
            }
            node = self.nodes.tree.parent(node)?;
        }
    }
}
