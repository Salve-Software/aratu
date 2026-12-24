//! The dependency graph, one per thread.

mod links;
pub(crate) mod nodes;

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::BTreeMap;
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

#[derive(Clone, Copy)]
struct Context {
    observer: NodeId,
    owner: NodeId,
}

impl Context {
    const OUTSIDE: Self = Self {
        observer: NodeId::NONE,
        owner: NodeId::NONE,
    };
}

struct Runtime {
    nodes: Vec<Node>,
    free: Vec<u32>,
    links: Vec<Link>,
    free_links: Vec<u32>,
    walk: Vec<u32>,
    context: Context,
    pending: Vec<NodeId>,
    flushed: usize,
    provided: BTreeMap<u32, Vec<(TypeId, Value)>>,
    released: Vec<Released>,
    batch_depth: u32,
    flushing: bool,
}

struct Running {
    id: NodeId,
    compute: Compute,
    old: Option<Value>,
}

enum Step {
    CheckSources(NodeId),
    Clean(NodeId),
    Run(Running),
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = const { RefCell::new(Runtime::new()) };
}

#[inline]
fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    let result = RUNTIME.try_with(|runtime| f(&mut runtime.borrow_mut()));
    result.expect("a thread that has not ended")
}

impl Runtime {
    const fn new() -> Self {
        Self {
            nodes: Vec::new(),
            free: Vec::new(),
            links: Vec::new(),
            free_links: Vec::new(),
            walk: Vec::new(),
            context: Context::OUTSIDE,
            pending: Vec::new(),
            flushed: 0,
            provided: BTreeMap::new(),
            released: Vec::new(),
            batch_depth: 0,
            flushing: false,
        }
    }

    fn enter(&mut self, context: Context) -> Context {
        std::mem::replace(&mut self.context, context)
    }

    fn restore(&mut self, context: Context) {
        self.context = context;
        if self.node(context.observer).is_none() {
            self.context.observer = NodeId::NONE;
        }
    }

    fn next_step(&mut self, id: NodeId) -> Option<Step> {
        let node = self.node_mut(id)?;
        match node.state {
            State::Clean => return None,
            State::Check => return Some(Step::CheckSources(id)),
            State::Dirty if node.holds_anything() => return Some(Step::Clean(id)),
            State::Dirty => {}
        }
        let compute = node.compute.take()?;
        let old = node.value.clone();
        node.deps_tail = NONE;
        self.context = Context {
            observer: id,
            owner: id,
        };
        Some(Step::Run(Running { id, compute, old }))
    }

    fn next_pending(&mut self) -> Option<Step> {
        loop {
            let id = *self.pending.get(self.flushed)?;
            self.flushed += 1;
            let step = self.next_step(id);
            if step.is_some() {
                return step;
            }
        }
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
            self.mark_readers_dirty(id.index);
        }
        old.map(|old| (Some(old), None))
    }

    fn begin_flush(&mut self) -> Option<Context> {
        if self.batch_depth > 0 || self.flushing || self.pending.is_empty() {
            return None;
        }
        self.flushing = true;
        Some(self.context)
    }

    // What has not run when an effect panics runs with the next change.
    fn end_flush(&mut self) {
        let flushed = std::mem::take(&mut self.flushed);
        self.pending.drain(..flushed);
        self.flushing = false;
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
        let node = runtime.node(id)?;
        let value = (node.state == State::Clean).then(|| node.value.clone());
        if tracked {
            runtime.track(id.index);
        }
        value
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
    let around = with(|runtime| {
        runtime.node_mut(id)?.value = Some(value);
        runtime.notify(id.index);
        runtime.begin_flush()
    });
    if let Some(around) = around {
        flush(around);
    }
}

fn refresh(id: NodeId) {
    let (around, step) = with(|runtime| (runtime.context, runtime.next_step(id)));
    settle(step, around);
}

fn settle(mut step: Option<Step>, around: Context) {
    while let Some(now) = step {
        step = match now {
            Step::Run(running) => return run(running, around, |_| ()),
            Step::CheckSources(id) => {
                check_sources(id);
                with(|runtime| runtime.next_step(id))
            }
            Step::Clean(id) => {
                dispose_owned(id);
                with(|runtime| runtime.next_step(id))
            }
        };
    }
}

fn check_sources(id: NodeId) {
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
    with(|runtime| {
        if let Some(node) = runtime.node_mut(id)
            && node.state == State::Check
        {
            node.state = State::Clean;
        }
    });
}

fn run<R>(running: Running, around: Context, then: impl FnOnce(&mut Runtime) -> R) -> R {
    let Running {
        id,
        mut compute,
        old,
    } = running;
    let if_it_panics = OnDrop(|runtime| runtime.restore(around));
    let computed = compute(old);
    std::mem::forget(if_it_panics);
    let finished = with(|runtime| {
        runtime.restore(around);
        match runtime.finish(id, compute, computed) {
            None => Ok(then(runtime)),
            Some(released) => Err((released, then)),
        }
    });
    finished.unwrap_or_else(|(released, then)| {
        drop(released);
        with(then)
    })
}

pub(crate) fn run_now(id: NodeId) {
    refresh(id);
}

fn flush(around: Context) {
    let _end = OnDrop(Runtime::end_flush);
    let mut step = with(Runtime::next_pending);
    while let Some(now) = step {
        step = if let Step::Run(running) = now {
            run(running, around, Runtime::next_pending)
        } else {
            settle(Some(now), around);
            with(Runtime::next_pending)
        };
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
    if let Some(around) = with(Runtime::begin_flush) {
        flush(around);
    }
    result
}

pub(crate) fn untrack<R>(f: impl FnOnce() -> R) -> R {
    let owner = with(|runtime| runtime.context.owner);
    within(owner, f)
}

pub(crate) fn unowned<R>(f: impl FnOnce() -> R) -> R {
    within(NodeId::NONE, f)
}

pub(crate) fn scoped<R>(owner: NodeId, f: impl FnOnce() -> R) -> R {
    within(owner, f)
}

fn within<R>(owner: NodeId, f: impl FnOnce() -> R) -> R {
    let inside = Context {
        observer: NodeId::NONE,
        owner,
    };
    let around = with(|runtime| runtime.enter(inside));
    let _end = OnDrop(|runtime| runtime.restore(around));
    f()
}

pub(crate) fn owner() -> Option<NodeId> {
    let owner = with(|runtime| runtime.context.owner);
    (owner != NodeId::NONE).then_some(owner)
}

pub(crate) fn on_cleanup(cleanup: impl FnOnce() + 'static) {
    with(|runtime| runtime.add_cleanup(runtime.context.owner, Box::new(cleanup)));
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
        let mut runtime = Runtime::new();
        let parent = runtime.create(Kind::Scope, None, None);
        runtime.context.owner = parent;
        let kept = runtime.create(Kind::Signal, None, None);
        for _ in 0..1024 {
            let child = runtime.create(Kind::Scope, None, None);
            runtime.release(child);
        }
        let owned = &runtime.node(parent).expect("live parent").owned;
        assert!(owned.len() <= 8, "{} retained child IDs", owned.len());
        assert_eq!(owned[0], kept);
        runtime.context.owner = NodeId::NONE;
        let unrelated = runtime.create(Kind::Scope, None, None);
        runtime.release(parent);
        assert!(runtime.node(kept).is_none());
        assert!(
            runtime.node(unrelated).is_some(),
            "a reused slot has a new owner"
        );
    }
}
