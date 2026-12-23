//! The dependency graph, one per thread.

mod links;
pub(crate) mod nodes;

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

use links::Link;
use nodes::{Kind, Node, NodeId, Released, State};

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
    released: Vec<Released>,
    batch_depth: u32,
    flushing: bool,
}

struct Running {
    compute: Compute,
    old: Option<Value>,
    observer: Option<NodeId>,
    owner: Option<NodeId>,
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
        Some(Running {
            compute,
            old,
            observer: self.observer.replace(id),
            owner: self.owner.replace(id),
        })
    }

    fn finish(&mut self, id: NodeId, compute: Compute, computed: Computed) -> Option<Released> {
        let Some(node) = self.node_mut(id) else {
            return Some((computed.value, Some(compute)));
        };
        node.compute = Some(compute);
        node.state = State::Clean;
        let old = computed.value.and_then(|value| node.value.replace(value));
        self.drop_stale_links(id.index);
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
        old.map(|old| (Some(old), None))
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
    if with(|runtime| runtime.holds_anything(id)) {
        dispose_owned(id);
    }
    let Some(running) = with(|runtime| runtime.begin(id)) else {
        return;
    };
    let Running {
        mut compute,
        old,
        observer,
        owner,
    } = running;
    let end = OnDrop(|runtime| (runtime.observer, runtime.owner) = (observer, owner));
    let computed = compute(old);
    drop(end);
    drop(with(|runtime| runtime.finish(id, compute, computed)));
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
    let _end = OnDrop(|runtime| {
        runtime.pending.clear();
        runtime.flushing = false;
    });
    let mut next = 0;
    while let Some(effect) = with(|runtime| runtime.pending.get(next).copied()) {
        next += 1;
        refresh(effect);
    }
}

// A guard, so that the state is also restored when the code of the app panics.
struct OnDrop<F: Fn(&mut Runtime)>(F);

impl<F: Fn(&mut Runtime)> Drop for OnDrop<F> {
    fn drop(&mut self) {
        with(&self.0);
    }
}

pub(crate) fn batch<R>(f: impl FnOnce() -> R) -> R {
    with(|runtime| runtime.batch_depth += 1);
    let end = OnDrop(|runtime| runtime.batch_depth -= 1);
    let result = f();
    drop(end);
    flush();
    result
}

pub(crate) fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let owner = owner();
    within(owner, f)
}

pub(crate) fn unowned<R>(f: impl FnOnce() -> R) -> R {
    within(None, f)
}

pub(crate) fn scoped<R>(owner: NodeId, f: impl FnOnce() -> R) -> R {
    within(Some(owner), f)
}

fn within<R>(owner: Option<NodeId>, f: impl FnOnce() -> R) -> R {
    let (observer, owner) = with(|runtime| {
        let owner = std::mem::replace(&mut runtime.owner, owner);
        (runtime.observer.take(), owner)
    });
    let _end = OnDrop(|runtime| (runtime.observer, runtime.owner) = (observer, owner));
    f()
}

pub(crate) fn owner() -> Option<NodeId> {
    with(|runtime| runtime.owner)
}

pub(crate) fn on_cleanup(cleanup: impl FnOnce() + 'static) {
    with(|runtime| {
        if let Some(owner) = runtime.owner {
            runtime.add_cleanup(owner, Box::new(cleanup));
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
    releasing(|runtime| runtime.stop(id));
    run_cleanups(id);
    releasing(|runtime| runtime.release(id));
}

fn dispose_owned(id: NodeId) {
    run_cleanups(id);
    releasing(|runtime| {
        runtime.release_owned(id);
        runtime.forget_contexts(id);
    });
}

fn run_cleanups(id: NodeId) {
    let cleanups = with(|runtime| runtime.take_cleanups(id));
    if !cleanups.is_empty() {
        releasing(|runtime| runtime.stop_owned(id));
        unowned(|| cleanups.into_iter().for_each(|cleanup| cleanup()));
    }
}

// Values and closures are dropped outside of the runtime, because their `Drop` can use it.
fn releasing(f: impl FnOnce(&mut Runtime)) {
    let mut released = with(|runtime| {
        f(runtime);
        std::mem::take(&mut runtime.released)
    });
    released.clear();
    with(|runtime| {
        if runtime.released.capacity() < released.capacity() {
            runtime.released = released;
        }
    });
}

pub(crate) fn freeze(id: NodeId, kept: &[NodeId]) {
    releasing(|runtime| runtime.freeze(id, kept));
}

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
            runtime.release(child);
        }
        let owned = &runtime.node(parent).expect("live parent").owned;
        assert!(owned.len() <= 8, "{} retained child IDs", owned.len());
        assert_eq!(owned[0], kept);
        runtime.owner = None;
        let unrelated = runtime.create(Kind::Scope, None, None);
        runtime.release(parent);
        assert!(runtime.node(kept).is_none());
        assert!(
            runtime.node(unrelated).is_some(),
            "a reused slot has a new owner"
        );
    }
}
