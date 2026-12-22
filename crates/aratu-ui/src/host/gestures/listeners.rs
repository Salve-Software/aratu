//! The handlers of the elements, and how they are called.

use aratu_scene::Scene;
use rustc_hash::FxHashMap;

use super::aims::Tapped;
use super::pans::{Pan, PanSpec};
use crate::host::links::Link;
use crate::host::nodes::NodeRef;
use crate::host::pinches::{Pinch, PinchHandler};
use crate::host::{Host, with};

pub(crate) type Tap = Box<dyn FnMut()>;

pub(crate) type DoubleTap = Box<dyn FnMut(Tapped)>;

pub(crate) type Step = Box<dyn FnMut(bool)>;

pub(crate) type Press = Box<dyn FnMut(bool)>;

/// What a pointer that moved leaves to be told outside the host.
#[derive(Default)]
pub(crate) struct Told {
    pub(crate) released: [Option<NodeRef>; 2],
    pub(crate) panned: [Option<(NodeRef, Pan)>; 2],
    pub(crate) pinched: Option<(NodeRef, Pinch)>,
}

impl Told {
    /// What one pointer leaves: what it no longer presses, and what it panned.
    pub(crate) fn of_one(released: Option<NodeRef>, panned: Option<(NodeRef, Pan)>) -> Self {
        Self {
            released: [released, None],
            panned: [panned, None],
            pinched: None,
        }
    }

    pub(crate) fn of_pinch(pinched: Option<(NodeRef, Pinch)>) -> Self {
        Self {
            pinched,
            ..Self::default()
        }
    }
}

/// What hears each node as it is touched.
#[derive(Default)]
pub(crate) struct Listeners {
    pub(crate) taps: FxHashMap<usize, Tap>,
    pub(crate) presses: FxHashMap<usize, Press>,
    pub(crate) links: FxHashMap<usize, Vec<Link>>,
    pub(crate) holds: FxHashMap<usize, Tap>,
    pub(crate) doubles: FxHashMap<usize, DoubleTap>,
    pub(crate) steps: FxHashMap<usize, Step>,
    pub(crate) pans: FxHashMap<usize, PanSpec>,
    pub(crate) pinches: FxHashMap<usize, PinchHandler>,
}

/// Runs an element's handler outside the host, which it may come back into.
pub(crate) fn call<H>(
    target: NodeRef,
    handlers: fn(&mut Host) -> &mut FxHashMap<usize, H>,
    run: impl FnOnce(&mut H),
) {
    let handler = with(|host| match host.holds(target) {
        true => handlers(host).remove(&target.node),
        false => None,
    });
    let Some(mut handler) = handler else { return };
    run(&mut handler);
    with(|host| {
        if host.holds(target) {
            handlers(host).insert(target.node, handler);
        }
    });
}

pub(crate) fn tap(target: NodeRef) {
    call(target, |host| &mut host.listeners.taps, |tap| tap());
}

pub(crate) fn set_pressed(target: Option<NodeRef>, down: bool) {
    if let Some(target) = target {
        call(
            target,
            |host| &mut host.listeners.presses,
            |press| press(down),
        );
    }
}

/// Tells the elements a pointer moved, once the host is free.
pub(crate) fn tell(told: Told) {
    for released in told.released {
        set_pressed(released, false);
    }
    for (target, pan) in told.panned.into_iter().flatten() {
        call(
            target,
            |host| &mut host.listeners.pans,
            |spec| (spec.handler)(pan),
        );
    }
    if let Some((target, pinch)) = told.pinched {
        call(
            target,
            |host| &mut host.listeners.pinches,
            |handler| handler(pinch),
        );
    }
}

/// The element a tap at the point goes to: the innermost one under it with `on_tap`.
pub(crate) fn tappable_at(scene: &Scene, x: f32, y: f32) -> Option<NodeRef> {
    with(|host| host.handling(host.node_at(scene, x, y)?, &host.listeners.taps))
}

impl Host {
    pub(crate) fn ancestors(&self, node: Option<usize>) -> impl Iterator<Item = usize> + '_ {
        std::iter::successors(node, |node| self.nodes.tree.parent(*node))
    }

    pub(crate) fn node_at(&self, scene: &Scene, x: f32, y: f32) -> Option<usize> {
        let hit = scene.hit_test(x, y)?;
        self.boxes.by_quad.get(&(hit.layer, hit.quad)).copied()
    }

    /// The nearest of `node` and its ancestors that has a handler in `handlers`.
    pub(crate) fn handling<H>(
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
