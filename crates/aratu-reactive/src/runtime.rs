//! The dependency graph, one per thread.

#[cfg(feature = "hosted")]
pub(crate) mod apps;
pub(crate) mod counted;
mod links;
pub(crate) mod nodes;
pub(crate) mod once;
mod owners;

use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::BTreeMap;
use std::rc::Rc;

use links::Link;
use nodes::{Kind, Node, NodeId, State};
use owners::{Family, Released};

pub(crate) type Value = Rc<dyn Any>;
pub(crate) type Compute = Box<dyn FnMut(NodeId) -> bool>;
type Cleanup = Box<dyn FnOnce()>;

const NONE: u32 = u32::MAX;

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

// A node of which a source may have changed, and the first of its links that was not looked at.
#[derive(Clone, Copy)]
struct Checked {
    id: NodeId,
    link: u32,
    revision: u32,
}

struct Runtime {
    nodes: Vec<Node>,
    families: Vec<Family>,
    free: Vec<u32>,
    links: Vec<Link>,
    free_links: Vec<u32>,
    walk: Vec<u32>,
    context: Context,
    checked: Vec<Checked>,
    pending: Vec<NodeId>,
    flushed: usize,
    checked_around: usize,
    cleanups: BTreeMap<u32, Vec<Cleanup>>,
    provided: BTreeMap<u32, Vec<(TypeId, Value)>>,
    released: Vec<Released>,
    batch_depth: u32,
    flushing: bool,
    #[cfg(feature = "hosted")]
    apps: apps::Apps,
}

struct Running {
    id: NodeId,
    compute: Compute,
}

enum Step {
    Check(NodeId),
    Clean(NodeId),
    Run(Running),
}

thread_local! {
    static RUNTIME: RefCell<Runtime> = const { RefCell::new(Runtime::new()) };
}

#[cfg(test)]
thread_local! {
    pub(crate) static BORROWS: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

#[inline]
fn with<R>(f: impl FnOnce(&mut Runtime) -> R) -> R {
    #[cfg(test)]
    BORROWS.set(BORROWS.get() + 1);
    let result = RUNTIME.try_with(|runtime| f(&mut runtime.borrow_mut()));
    result.expect("a thread that has not ended")
}

impl Runtime {
    const fn new() -> Self {
        Self {
            nodes: Vec::new(),
            families: Vec::new(),
            free: Vec::new(),
            links: Vec::new(),
            free_links: Vec::new(),
            walk: Vec::new(),
            context: Context::OUTSIDE,
            checked: Vec::new(),
            pending: Vec::new(),
            flushed: 0,
            checked_around: 0,
            cleanups: BTreeMap::new(),
            provided: BTreeMap::new(),
            released: Vec::new(),
            batch_depth: 0,
            flushing: false,
            #[cfg(feature = "hosted")]
            apps: apps::Apps::new(),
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

    #[inline]
    fn next_step(&mut self, id: NodeId) -> Option<Step> {
        match self.node(id)?.state {
            State::Clean => return None,
            State::Check => return Some(Step::Check(id)),
            State::Dirty if self.holds_anything(id.index) => return Some(Step::Clean(id)),
            State::Dirty => {}
        }
        let node = &mut self.nodes[id.index as usize];
        let compute = node.compute.take()?;
        node.deps_tail = NONE;
        self.context = Context {
            observer: id,
            owner: id,
        };
        Some(Step::Run(Running { id, compute }))
    }

    #[expect(clippy::inline_always, reason = "it runs once per effect")]
    #[inline(always)]
    fn next_pending(&mut self) -> Option<Step> {
        loop {
            let id = *self.pending.get(self.flushed)?;
            self.flushed += 1;
            #[cfg(feature = "hosted")]
            if self.waits_for_its_app(id) {
                continue;
            }
            let step = self.next_step(id);
            if step.is_some() {
                return step;
            }
        }
    }

    // Its sources are looked at before what is checked already, which waits for it.
    fn check(&mut self, id: NodeId) {
        let is_in_a_circle = self.checked.len() > self.nodes.len();
        assert!(!is_in_a_circle, "two memos read each other");
        if let Some(node) = self.node(id) {
            let (link, revision) = (node.deps, node.revision);
            self.checked.push(Checked { id, link, revision });
        }
    }

    fn next_checked(&mut self, around: usize) -> Option<Step> {
        while self.checked.len() > around {
            let last = self.checked.len() - 1;
            let Checked { id, link, revision } = self.checked[last];
            let next = if self.is_settled(id, link, revision) {
                self.checked.pop();
                id
            } else {
                let (source, next) = self.dependency(link);
                self.checked[last].link = next;
                source
            };
            match self.next_step(next) {
                Some(Step::Check(source)) => self.check(source),
                None => {}
                step => return step,
            }
        }
        None
    }

    fn is_settled(&mut self, id: NodeId, link: u32, revision: u32) -> bool {
        let Some(node) = self.node_mut(id) else {
            return true;
        };
        if node.state == State::Check && node.revision != revision {
            node.state = State::Dirty;
        } else if node.state == State::Check && link == NONE {
            node.state = State::Clean;
        }
        node.state != State::Check
    }

    fn next_checked_or_pending(&mut self) -> Option<Step> {
        loop {
            let step = self.next_checked(self.checked_around);
            if step.is_some() {
                return step;
            }
            match self.next_pending()? {
                Step::Check(id) => self.check(id),
                step => return Some(step),
            }
        }
    }

    fn finish_or_give_back(
        &mut self,
        id: NodeId,
        compute: Compute,
        has_changed: bool,
    ) -> Option<Compute> {
        let Some(node) = self.node_mut(id) else {
            return Some(compute);
        };
        node.compute = Some(compute);
        node.state = State::Clean;
        self.drop_stale_links(id.index);
        if has_changed {
            self.mark_readers_dirty(id.index);
        }
        None
    }

    #[inline]
    fn read_settled(&mut self, id: NodeId, tracked: bool) -> Option<Value> {
        let node = self.node(id)?;
        let is_settled = node.state == State::Clean;
        let value = if is_settled { node.value.clone() } else { None };
        if tracked {
            self.track(id.index);
        }
        value
    }

    fn begin_flush(&mut self) -> Option<Context> {
        if self.batch_depth > 0 || self.flushing || self.pending.is_empty() {
            return None;
        }
        self.flushing = true;
        self.checked_around = self.checked.len();
        Some(self.context)
    }

    // What has not run when an effect panics runs with the next change.
    fn end_flush(&mut self) {
        let flushed = std::mem::take(&mut self.flushed);
        self.pending.drain(..flushed);
        self.checked.truncate(self.checked_around);
        self.flushing = false;
    }
}

pub(crate) fn create(kind: Kind, value: Option<Value>, compute: Option<Compute>) -> NodeId {
    with(|runtime| runtime.create(kind, value, compute))
}

pub(crate) fn is_alive(id: NodeId) -> bool {
    with(|runtime| runtime.node(id).is_some())
}

pub(crate) fn is_inside(id: NodeId, owner: NodeId) -> bool {
    with(|runtime| runtime.is_inside(id, owner))
}

pub(crate) fn read(id: NodeId, tracked: bool) -> Option<Value> {
    match with(|runtime| runtime.read_settled(id, tracked)) {
        None => read_when_settled(id),
        settled => settled,
    }
}

#[cold]
fn read_when_settled(id: NodeId) -> Option<Value> {
    refresh(id);
    with(|runtime| runtime.node(id).and_then(|node| node.value.clone()))
}

pub(crate) fn take(id: NodeId) -> Option<Value> {
    with(|runtime| runtime.node_mut(id).and_then(|node| node.value.take()))
}

pub(crate) fn put(id: NodeId, value: Value) {
    let _released = with(|runtime| match runtime.node_mut(id) {
        Some(node) => node.value.replace(value),
        None => Some(value),
    });
}

pub(crate) fn write(id: NodeId, value: Value) {
    let around = with(|runtime| {
        runtime.node_mut(id)?.value = Some(value);
        runtime.notify(id.index);
        runtime.begin_flush()
    });
    once::tell_change(id);
    if let Some(around) = around {
        flush(around);
    }
}

fn refresh(id: NodeId) {
    let (around, checked, step) = with(|runtime| {
        let (around, checked) = (runtime.context, runtime.checked.len());
        (around, checked, runtime.next_step(id))
    });
    match step {
        None => {}
        Some(Step::Run(running)) => run(running, around, |_| ()),
        Some(step) => {
            let if_it_panics = OnDrop(|runtime| runtime.checked.truncate(checked));
            settle(step, around, |runtime| runtime.next_checked(checked));
            std::mem::forget(if_it_panics);
        }
    }
}

fn settle(first: Step, around: Context, next: impl Fn(&mut Runtime) -> Option<Step>) {
    let mut step = Some(first);
    while let Some(now) = step {
        let id = match now {
            Step::Run(running) => {
                step = run(running, around, &next);
                continue;
            }
            Step::Clean(id) => {
                dispose_owned(id);
                id
            }
            Step::Check(id) => id,
        };
        step = with(|runtime| {
            runtime.check(id);
            next(runtime)
        });
    }
}

fn run<R>(running: Running, around: Context, then: impl FnOnce(&mut Runtime) -> R) -> R {
    let Running { id, mut compute } = running;
    counted::note_run();
    let if_it_panics = OnDrop(|runtime| runtime.restore(around));
    let has_changed = compute(id);
    std::mem::forget(if_it_panics);
    let finished = with(|runtime| {
        runtime.restore(around);
        match runtime.finish_or_give_back(id, compute, has_changed) {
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
    #[cfg(feature = "hosted")]
    let _wake = apps::WakeAfterFlush;
    let _end = OnDrop(Runtime::end_flush);
    let mut step = with(Runtime::next_pending);
    while let Some(now) = step {
        step = match now {
            Step::Run(running) => run(running, around, Runtime::next_pending),
            step => return settle(step, around, Runtime::next_checked_or_pending),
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

pub(crate) fn is_tracking() -> bool {
    with(|runtime| runtime.context.observer != NodeId::NONE)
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
    let _unowned = with(|runtime| {
        let owner = runtime.context.owner;
        runtime.add_cleanup_or_give_back(owner, Box::new(cleanup))
    });
}

pub(crate) fn effects_reading(id: NodeId) -> Option<Vec<NodeId>> {
    with(|runtime| {
        let readers = runtime.readers(id);
        let effects = readers.map(|(kind, reader)| (kind == Kind::Effect).then_some(reader));
        effects.collect()
    })
}

pub(crate) fn effects_and_memos_reading(id: NodeId) -> (Vec<NodeId>, bool) {
    with(|runtime| {
        let mut has_memos = false;
        let readers = runtime.readers(id).filter_map(|(kind, reader)| {
            has_memos |= kind != Kind::Effect;
            (kind == Kind::Effect).then_some(reader)
        });
        (readers.collect(), has_memos)
    })
}

pub(crate) fn mark(id: NodeId) -> u8 {
    with(|runtime| runtime.node(id).map_or(0, |node| node.mark))
}

pub(crate) fn set_mark(id: NodeId, mark: u8) {
    with(|runtime| {
        if let Some(node) = runtime.node_mut(id) {
            node.mark = mark;
        }
    });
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

pub(crate) fn abandon(id: NodeId) {
    releasing(|runtime| runtime.stop(id));
    let never_run = with(|runtime| runtime.take_cleanups(id));
    drop(never_run);
    releasing(|runtime| runtime.release(id));
}

fn dispose_owned(id: NodeId) {
    run_cleanups(id);
    releasing(|runtime| {
        runtime.release_owned(id);
        if runtime.node(id).is_some() {
            runtime.forget_contexts(id.index);
        }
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
    fn what_ends_leaves_the_list_of_its_owner() {
        let mut runtime = Runtime::new();
        let parent = runtime.create(Kind::Scope, None, None);
        runtime.context.owner = parent;
        let kept = [(); 3].map(|()| {
            let child = runtime.create(Kind::Scope, None, None);
            runtime.release(child);
            runtime.create(Kind::Signal, None, None)
        });
        runtime.release(kept[1]);
        assert_eq!(runtime.nodes.len(), 4, "the slots are taken again");
        runtime.context.owner = NodeId::NONE;
        let unrelated = runtime.create(Kind::Scope, None, None);
        assert!(runtime.holds_anything(parent.index));
        runtime.release(kept[0]);
        runtime.release(kept[2]);
        assert!(!runtime.holds_anything(parent.index));

        runtime.context.owner = parent;
        let last = runtime.create(Kind::Signal, None, None);
        runtime.release(parent);
        assert!(runtime.node(last).is_none());
        assert!(
            runtime.node(unrelated).is_some(),
            "a reused slot has a new owner"
        );
    }
}
