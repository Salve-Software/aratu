use std::any::{Any, TypeId};
use std::cell::RefCell;
use std::collections::HashMap;
use std::rc::Rc;

pub(crate) type Value = Rc<dyn Any>;
pub(crate) type Compute = Box<dyn FnMut(Option<Value>) -> Computed>;
type Cleanup = Box<dyn FnOnce()>;

const NONE: u32 = u32::MAX;

pub(crate) struct Computed {
    pub value: Option<Value>,
    pub changed: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeId {
    index: u32,
    generation: u32,
}

#[derive(Clone, Copy, PartialEq, Eq)]
enum State {
    Clean,
    Check,
    Dirty,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Kind {
    Signal,
    Memo,
    Effect,
    Scope,
}

/// `observer` read `source`; the edge is on one's dependency list and the other's subscriber list.
#[derive(Clone, Copy)]
struct Link {
    source: u32,
    observer: u32,
    prev_dep: u32,
    next_dep: u32,
    prev_sub: u32,
    next_sub: u32,
}

struct Node {
    generation: u32,
    alive: bool,
    kind: Kind,
    state: State,
    value: Option<Value>,
    compute: Option<Compute>,
    deps: u32,
    deps_tail: u32,
    subs: u32,
    subs_tail: u32,
    revision: u32,
    owner: u32,
    owned: Vec<NodeId>,
    cleanups: Vec<Cleanup>,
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
    fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes
            .get(id.index as usize)
            .filter(|node| node.alive && node.generation == id.generation)
    }

    fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes
            .get_mut(id.index as usize)
            .filter(|node| node.alive && node.generation == id.generation)
    }

    fn create(&mut self, kind: Kind, value: Option<Value>, compute: Option<Compute>) -> NodeId {
        let state = if compute.is_some() {
            State::Dirty
        } else {
            State::Clean
        };
        let owner = self.owner.map_or(NONE, |owner| owner.index);
        let fresh = |generation| Node {
            generation,
            alive: true,
            kind,
            state,
            value,
            compute,
            deps: NONE,
            deps_tail: NONE,
            subs: NONE,
            subs_tail: NONE,
            revision: 0,
            owner,
            owned: Vec::new(),
            cleanups: Vec::new(),
        };
        let id = match self.free.pop() {
            Some(index) => {
                let generation = self.nodes[index as usize].generation;
                self.nodes[index as usize] = fresh(generation);
                NodeId { index, generation }
            }
            None => {
                self.nodes.push(fresh(0));
                NodeId {
                    index: self.nodes.len() as u32 - 1,
                    generation: 0,
                }
            }
        };
        if let Some(owner) = self.owner {
            self.adopt(owner, id);
        }
        id
    }

    /// Reclaim disposed child IDs before growing, leaving room for another batch of children.
    fn adopt(&mut self, owner: NodeId, child: NodeId) {
        let Some(parent) = self.node_mut(owner) else {
            return;
        };
        let capacity = parent.owned.capacity();
        if capacity == 0 || parent.owned.len() < capacity {
            parent.owned.push(child);
            return;
        }
        let mut owned = std::mem::take(&mut parent.owned);
        owned.retain(|id| self.node(*id).is_some());
        if owned.len() > capacity / 2 {
            owned.reserve(capacity / 2 + 1);
        }
        owned.push(child);
        self.nodes[owner.index as usize].owned = owned;
    }

    /// Records that the running node read `source`, reusing the edge from the previous run.
    fn track(&mut self, source: NodeId) {
        let Some(observer) = self.observer else {
            return;
        };
        if observer == source || self.node(observer).is_none() || self.node(source).is_none() {
            return;
        }
        let (observer, source) = (observer.index, source.index);
        let tail = self.nodes[observer as usize].deps_tail;
        let next = match tail {
            NONE => self.nodes[observer as usize].deps,
            tail => {
                let tail = self.links[tail as usize];
                if tail.source == source {
                    return;
                }
                tail.next_dep
            }
        };
        if next != NONE && self.links[next as usize].source == source {
            self.nodes[observer as usize].deps_tail = next;
            return;
        }

        let prev_sub = self.nodes[source as usize].subs_tail;
        let link = Link {
            source,
            observer,
            prev_dep: tail,
            next_dep: next,
            prev_sub,
            next_sub: NONE,
        };
        let link = match self.free_links.pop() {
            Some(index) => {
                self.links[index as usize] = link;
                index
            }
            None => {
                self.links.push(link);
                self.links.len() as u32 - 1
            }
        };
        if next != NONE {
            self.links[next as usize].prev_dep = link;
        }
        match tail {
            NONE => self.nodes[observer as usize].deps = link,
            tail => self.links[tail as usize].next_dep = link,
        }
        match prev_sub {
            NONE => self.nodes[source as usize].subs = link,
            prev => self.links[prev as usize].next_sub = link,
        }
        self.nodes[source as usize].subs_tail = link;
        let observer = &mut self.nodes[observer as usize];
        observer.deps_tail = link;
        observer.revision = observer.revision.wrapping_add(1);
    }

    fn unlink(&mut self, index: u32) {
        let Link {
            source,
            observer,
            prev_dep,
            next_dep,
            prev_sub,
            next_sub,
        } = self.links[index as usize];
        match prev_dep {
            NONE => self.nodes[observer as usize].deps = next_dep,
            prev => self.links[prev as usize].next_dep = next_dep,
        }
        if next_dep != NONE {
            self.links[next_dep as usize].prev_dep = prev_dep;
        }
        let node = &mut self.nodes[observer as usize];
        if node.deps_tail == index {
            node.deps_tail = prev_dep;
        }
        node.revision = node.revision.wrapping_add(1);
        match prev_sub {
            NONE => self.nodes[source as usize].subs = next_sub,
            prev => self.links[prev as usize].next_sub = next_sub,
        }
        match next_sub {
            NONE => self.nodes[source as usize].subs_tail = prev_sub,
            next => self.links[next as usize].prev_sub = prev_sub,
        }
        self.free_links.push(index);
    }

    /// Drops the dependencies that the run that just ended did not read again.
    fn purge(&mut self, observer: u32) {
        let node = &self.nodes[observer as usize];
        let mut stale = match node.deps_tail {
            NONE => node.deps,
            tail => self.links[tail as usize].next_dep,
        };
        while stale != NONE {
            let next = self.links[stale as usize].next_dep;
            self.unlink(stale);
            stale = next;
        }
    }

    /// The source of this dependency and the next dependency.
    fn dependency(&self, link: u32) -> (NodeId, u32) {
        let Link {
            source, next_dep, ..
        } = self.links[link as usize];
        let generation = self.nodes[source as usize].generation;
        let source = NodeId {
            index: source,
            generation,
        };
        (source, next_dep)
    }

    fn notify(&mut self, source: NodeId) {
        let Some(node) = self.node(source) else {
            return;
        };
        let mut link = node.subs;
        while link != NONE {
            let Link {
                observer, next_sub, ..
            } = self.links[link as usize];
            self.mark(observer, State::Dirty);
            link = next_sub;
        }
    }

    /// The effects subscribed to a node; `None` when a memo is.
    fn effects_reading(&self, source: NodeId) -> Option<Vec<NodeId>> {
        let mut readers = Vec::new();
        let mut link = self.node(source).map_or(NONE, |node| node.subs);
        while link != NONE {
            let Link {
                observer, next_sub, ..
            } = self.links[link as usize];
            let node = &self.nodes[observer as usize];
            if node.kind != Kind::Effect {
                return None;
            }
            readers.push(NodeId {
                index: observer,
                generation: node.generation,
            });
            link = next_sub;
        }
        Some(readers)
    }

    fn mark(&mut self, index: u32, state: State) {
        if !self.stain(index, state) {
            return;
        }
        let mut walk = std::mem::take(&mut self.walk);
        walk.push(self.nodes[index as usize].subs);
        while let Some(link) = walk.pop() {
            if link == NONE {
                continue;
            }
            let Link {
                observer, next_sub, ..
            } = self.links[link as usize];
            walk.push(next_sub);
            if self.stain(observer, State::Check) {
                walk.push(self.nodes[observer as usize].subs);
            }
        }
        self.walk = walk;
    }

    /// Dirties the node and says whether it was clean, in which case its subscribers must check.
    fn stain(&mut self, index: u32, state: State) -> bool {
        let node = &mut self.nodes[index as usize];
        let was = node.state;
        if was == State::Dirty || was == state {
            return false;
        }
        node.state = state;
        if was != State::Clean {
            return false;
        }
        if node.kind == Kind::Effect {
            let generation = node.generation;
            self.pending.push(NodeId { index, generation });
        }
        true
    }

    fn release(&mut self, id: NodeId, cleanups: &mut Vec<Cleanup>) {
        let Some(node) = self.node_mut(id) else {
            return;
        };
        let owned = std::mem::take(&mut node.owned);
        cleanups.append(&mut node.cleanups);
        for child in owned {
            self.release(child, cleanups);
        }
        if self.node(id).is_none() {
            return;
        }
        let index = id.index as usize;
        while self.nodes[index].deps != NONE {
            self.unlink(self.nodes[index].deps);
        }
        while self.nodes[index].subs != NONE {
            self.unlink(self.nodes[index].subs);
        }
        let node = &mut self.nodes[index];
        node.alive = false;
        node.generation = node.generation.wrapping_add(1);
        node.value = None;
        node.compute = None;
        self.contexts.remove(&id.index);
        self.free.push(id.index);
    }

    /// Has nothing that a node owns run again, nor the node, but for the ones `kept`.
    fn still(&mut self, id: NodeId, kept: &[NodeId]) {
        let Some(node) = self.node_mut(id).filter(|_| !kept.contains(&id)) else {
            return;
        };
        node.compute = None;
        node.state = State::Clean;
        let owned = std::mem::take(&mut node.owned);
        for child in &owned {
            self.still(*child, kept);
        }
        let index = id.index as usize;
        self.nodes[index].owned = owned;
        while self.nodes[index].deps != NONE {
            self.unlink(self.nodes[index].deps);
        }
    }

    fn provide(&mut self, kind: TypeId, value: Value) {
        let owner = self.owner.map_or(NONE, |owner| owner.index);
        let provided = self.contexts.entry(owner).or_default();
        provided.retain(|(known, _)| *known != kind);
        provided.push((kind, value));
    }

    /// The value of a type that the running node, or the nearest of its owners, provides.
    fn context(&self, kind: TypeId) -> Option<Value> {
        if self.contexts.is_empty() {
            return None;
        }
        let mut at = self.owner.map_or(NONE, |owner| owner.index);
        loop {
            let provided = self.contexts.get(&at).into_iter().flatten();
            if let Some((_, value)) = provided.into_iter().find(|(known, _)| *known == kind) {
                return Some(Rc::clone(value));
            }
            if at == NONE {
                return None;
            }
            at = self.nodes[at as usize].owner;
        }
    }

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
