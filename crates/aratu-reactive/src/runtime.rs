//! What read what, and who owns whom: one graph for each thread.

mod links;
pub(crate) mod nodes;

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use links::Link;
use nodes::{Kind, Node, NodeId, State};

pub(crate) type Value = Rc<dyn Any>;
pub(crate) type Compute = Box<dyn FnMut(Option<Value>) -> Computed>;
type Cleanup = Box<dyn FnOnce()>;

const NONE: u32 = u32::MAX;

pub(crate) struct Computed {
    pub value: Option<Value>,
    pub changed: bool,
}

#[derive(Default)]
struct Runtime {
    nodes: Vec<Node>,
    free: Vec<u32>,
    links: Vec<Link>,
    free_links: Vec<u32>,
    walk: Vec<u32>,
    observer: Option<NodeId>,
    owner: Option<NodeId>,
    pending: Vec<NodeId>,
    contexts: HashMap<u32, Vec<(TypeId, Value)>>,
    batch_depth: u32,
    flushing: bool,
}

struct Running {
    compute: Compute,
    old: Option<Value>,
    observer: Option<NodeId>,
    owner: Option<NodeId>,
    cleanups: Vec<Cleanup>,
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = RefCell::new(Runtime::default());
}

fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    RUNTIME.with_borrow_mut(f)
}

impl Runtime {
    fn begin(&mut self, id: NodeId) -> Option<Running> {
        let node = self.node_mut(id)?;
        let compute = node.compute.take()?;
        let old = node.value.clone();
        node.deps_tail = NONE;
        let owned = std::mem::take(&mut node.owned);
        let mut cleanups = std::mem::take(&mut node.cleanups);
        for child in owned {
            self.release(child, &mut cleanups);
        }
        self.contexts.remove(&id.index);
        Some(Running {
            compute,
            old,
            observer: self.observer.replace(id),
            owner: self.owner.replace(id),
            cleanups,
        })
    }

    fn finish(
        &mut self,
        id: NodeId,
        compute: Compute,
        computed: Computed,
        saved: (Option<NodeId>, Option<NodeId>),
    ) {
        (self.observer, self.owner) = saved;
        let Some(node) = self.node_mut(id) else {
            return;
        };
        node.compute = Some(compute);
        node.state = State::Clean;
        if computed.value.is_some() {
            node.value = computed.value;
        }
        self.purge(id.index);
        if computed.changed {
            let mut link = self.nodes[id.index as usize].subs;
            while link != NONE {
                let Link {
                    observer, next_sub, ..
                } = self.links[link as usize];
                self.nodes[observer as usize].state = State::Dirty;
                link = next_sub;
            }
        }
    }
}

pub(crate) fn create(kind: Kind, value: Option<Value>, compute: Option<Compute>) -> NodeId {
    with(|runtime| runtime.create(kind, value, compute))
}

pub(crate) fn is_alive(id: NodeId) -> bool {
    with(|runtime| runtime.node(id).is_some())
}

pub(crate) fn read(id: NodeId, tracked: bool) -> Option<Value> {
    let settled = with(|runtime| {
        if tracked {
            runtime.track(id);
        }
        let node = runtime.node(id)?;
        (node.state == State::Clean).then(|| node.value.clone())
    });
    settled.unwrap_or_else(|| {
        refresh(id);
        with(|runtime| runtime.node(id).and_then(|node| node.value.clone()))
    })
}

pub(crate) fn take(id: NodeId) -> Option<Value> {
    with(|runtime| runtime.node_mut(id).and_then(|node| node.value.take()))
}

/// Puts back the value taken by `take` without notifying anyone.
pub(crate) fn put(id: NodeId, value: Value) {
    with(|runtime| {
        if let Some(node) = runtime.node_mut(id) {
            node.value = Some(value);
        }
    });
}

pub(crate) fn write(id: NodeId, value: Value) {
    with(|runtime| {
        if let Some(node) = runtime.node_mut(id) {
            node.value = Some(value);
            runtime.notify(id);
        }
    });
    flush();
}

fn refresh(id: NodeId) {
    let state = with(|runtime| runtime.node(id).map(|node| node.state));
    if state == Some(State::Check) {
        let mut cursor = with(|runtime| runtime.node(id).map(|node| (node.deps, node.revision)));
        while let Some((link, revision)) = cursor
            && link != NONE
        {
            let (source, next) = with(|runtime| runtime.dependency(link));
            refresh(source);
            cursor = with(|runtime| {
                let node = runtime.node_mut(id)?;
                if node.state != State::Check {
                    return None;
                }
                if node.revision != revision {
                    node.state = State::Dirty;
                    return None;
                }
                Some((next, revision))
            });
        }
    }
    let state = with(|runtime| runtime.node(id).map(|node| node.state));
    match state {
        Some(State::Dirty) => recompute(id),
        Some(State::Check) => with(|runtime| {
            if let Some(node) = runtime.node_mut(id) {
                node.state = State::Clean;
            }
        }),
        _ => {}
    }
}

fn recompute(id: NodeId) {
    let Some(running) = with(|runtime| runtime.begin(id)) else {
        return;
    };
    let Running {
        mut compute,
        old,
        observer,
        owner,
        cleanups,
    } = running;
    for cleanup in cleanups {
        cleanup();
    }
    let computed = compute(old);
    with(|runtime| runtime.finish(id, compute, computed, (observer, owner)));
}

pub(crate) fn run_now(id: NodeId) {
    refresh(id);
}

fn flush() {
    let ready = with(|runtime| {
        if runtime.batch_depth > 0 || runtime.flushing {
            return false;
        }
        runtime.flushing = true;
        true
    });
    if !ready {
        return;
    }
    let mut next = 0;
    while let Some(effect) = with(|runtime| runtime.pending.get(next).copied()) {
        next += 1;
        refresh(effect);
    }
    with(|runtime| {
        runtime.pending.clear();
        runtime.flushing = false;
    });
}

pub(crate) fn batch<R>(f: impl FnOnce() -> R) -> R {
    with(|runtime| runtime.batch_depth += 1);
    let result = f();
    with(|runtime| runtime.batch_depth -= 1);
    flush();
    result
}

pub(crate) fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let observer = with(|runtime| runtime.observer.take());
    let result = f();
    with(|runtime| runtime.observer = observer);
    result
}

pub(crate) fn unowned<R>(f: impl FnOnce() -> R) -> R {
    let saved = with(|runtime| (runtime.observer.take(), runtime.owner.take()));
    let result = f();
    with(|runtime| (runtime.observer, runtime.owner) = saved);
    result
}

pub(crate) fn scoped<R>(owner: NodeId, f: impl FnOnce() -> R) -> R {
    let saved = with(|runtime| (runtime.observer.take(), runtime.owner.replace(owner)));
    let result = f();
    with(|runtime| (runtime.observer, runtime.owner) = saved);
    result
}

pub(crate) fn owner() -> Option<NodeId> {
    with(|runtime| runtime.owner)
}

pub(crate) fn on_cleanup(cleanup: impl FnOnce() + 'static) {
    with(|runtime| {
        if let Some(owner) = runtime.owner
            && let Some(owner) = runtime.node_mut(owner)
        {
            owner.cleanups.push(Box::new(cleanup));
        }
    });
}

pub(crate) fn effects_reading(id: NodeId) -> Option<Vec<NodeId>> {
    with(|runtime| runtime.effects_reading(id))
}

pub(crate) fn provide<T: 'static>(value: T) {
    with(|runtime| runtime.provide(TypeId::of::<T>(), Rc::new(value)));
}

pub(crate) fn context<T: 'static>() -> Option<Rc<T>> {
    with(|runtime| runtime.context(TypeId::of::<T>()))?
        .downcast()
        .ok()
}

pub(crate) fn dispose(id: NodeId) {
    let mut cleanups = Vec::new();
    with(|runtime| runtime.release(id, &mut cleanups));
    for cleanup in cleanups {
        cleanup();
    }
}

pub(crate) fn still(id: NodeId, kept: &[NodeId]) {
    with(|runtime| runtime.still(id, kept));
}

/// How many edges are in use and how many have been allocated, on this thread.
#[cfg(test)]
pub(crate) fn links() -> (usize, usize) {
    with(|runtime| {
        let allocated = runtime.links.len();
        (allocated - runtime.free_links.len(), allocated)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_long_lived_scope_does_not_accumulate_disposed_children() {
        let mut runtime = Runtime::default();
        let parent = runtime.create(Kind::Scope, None, None);
        runtime.owner = Some(parent);
        let kept = runtime.create(Kind::Signal, None, None);
        for _ in 0..1024 {
            let child = runtime.create(Kind::Scope, None, None);
            runtime.release(child, &mut Vec::new());
        }
        let owned = &runtime.node(parent).expect("live parent").owned;
        assert!(owned.len() <= 8, "{} retained child IDs", owned.len());
        assert_eq!(owned[0], kept);
        runtime.owner = None;
        let unrelated = runtime.create(Kind::Scope, None, None);
        runtime.release(parent, &mut Vec::new());
        assert!(runtime.node(kept).is_none());
        assert!(
            runtime.node(unrelated).is_some(),
            "a reused slot has a new owner"
        );
    }
}
