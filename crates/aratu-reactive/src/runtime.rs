use std::any::Any;
use std::cell::RefCell;
use std::rc::Rc;

pub(crate) type Value = Rc<dyn Any>;
pub(crate) type Compute = Box<dyn FnMut(Option<Value>) -> Computed>;
type Cleanup = Box<dyn FnOnce()>;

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

struct Node {
    generation: u32,
    alive: bool,
    kind: Kind,
    state: State,
    value: Option<Value>,
    compute: Option<Compute>,
    sources: Vec<NodeId>,
    subscribers: Vec<NodeId>,
    owned: Vec<NodeId>,
    cleanups: Vec<Cleanup>,
}

#[derive(Default)]
struct Runtime {
    nodes: Vec<Node>,
    free: Vec<u32>,
    observer: Option<NodeId>,
    owner: Option<NodeId>,
    pending: Vec<NodeId>,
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
        let fresh = |generation| Node {
            generation,
            alive: true,
            kind,
            state,
            value,
            compute,
            sources: Vec::new(),
            subscribers: Vec::new(),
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
        if let Some(owner) = self.owner
            && let Some(owner) = self.node_mut(owner)
        {
            owner.owned.push(id);
        }
        id
    }

    fn track(&mut self, source: NodeId) {
        let Some(observer) = self.observer else {
            return;
        };
        if observer == source {
            return;
        }
        let Some(node) = self.node_mut(observer) else {
            return;
        };
        if node.sources.contains(&source) {
            return;
        }
        node.sources.push(source);
        if let Some(node) = self.node_mut(source) {
            node.subscribers.push(observer);
        }
    }

    fn notify(&mut self, source: NodeId) {
        let Some(node) = self.node(source) else {
            return;
        };
        for subscriber in node.subscribers.clone() {
            self.mark(subscriber, State::Dirty);
        }
    }

    fn mark(&mut self, id: NodeId, state: State) {
        let Some(node) = self.node_mut(id) else {
            return;
        };
        let was = node.state;
        if was == State::Dirty || was == state {
            return;
        }
        node.state = state;
        if node.kind == Kind::Effect && was == State::Clean {
            self.pending.push(id);
        }
        if was == State::Clean {
            let subscribers = self.node(id).map(|node| node.subscribers.clone());
            for subscriber in subscribers.unwrap_or_default() {
                self.mark(subscriber, State::Check);
            }
        }
    }

    fn unlink_sources(&mut self, id: NodeId) {
        let Some(node) = self.node_mut(id) else {
            return;
        };
        for source in std::mem::take(&mut node.sources) {
            if let Some(source) = self.node_mut(source) {
                source.subscribers.retain(|subscriber| *subscriber != id);
            }
        }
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
        self.unlink_sources(id);
        let Some(node) = self.node_mut(id) else {
            return;
        };
        for subscriber in std::mem::take(&mut node.subscribers) {
            if let Some(subscriber) = self.node_mut(subscriber) {
                subscriber.sources.retain(|source| *source != id);
            }
        }
        let node = &mut self.nodes[id.index as usize];
        node.alive = false;
        node.generation = node.generation.wrapping_add(1);
        node.value = None;
        node.compute = None;
        self.free.push(id.index);
    }

    fn begin(&mut self, id: NodeId) -> Option<Running> {
        let mut cleanups = Vec::new();
        let node = self.node_mut(id)?;
        let owned = std::mem::take(&mut node.owned);
        cleanups.append(&mut node.cleanups);
        for child in owned {
            self.release(child, &mut cleanups);
        }
        self.unlink_sources(id);
        let node = self.node_mut(id)?;
        let running = Running {
            compute: node.compute.take()?,
            old: node.value.clone(),
            observer: self.observer.replace(id),
            owner: self.owner.replace(id),
            cleanups,
        };
        Some(running)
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
        if computed.changed {
            for subscriber in node.subscribers.clone() {
                if let Some(subscriber) = self.node_mut(subscriber) {
                    subscriber.state = State::Dirty;
                }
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
    if tracked {
        with(|runtime| runtime.track(id));
    }
    refresh(id);
    with(|runtime| runtime.node(id).and_then(|node| node.value.clone()))
}

pub(crate) fn take(id: NodeId) -> Option<Value> {
    with(|runtime| runtime.node_mut(id).and_then(|node| node.value.take()))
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
        let sources = with(|runtime| runtime.node(id).map(|node| node.sources.clone()));
        for source in sources.unwrap_or_default() {
            refresh(source);
            let dirty = with(|runtime| runtime.node(id).map(|node| node.state == State::Dirty));
            if dirty != Some(false) {
                break;
            }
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

pub(crate) fn scoped<R>(owner: NodeId, f: impl FnOnce() -> R) -> R {
    let saved = with(|runtime| (runtime.observer.take(), runtime.owner.replace(owner)));
    let result = f();
    with(|runtime| (runtime.observer, runtime.owner) = saved);
    result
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

pub(crate) fn dispose(id: NodeId) {
    let mut cleanups = Vec::new();
    with(|runtime| runtime.release(id, &mut cleanups));
    for cleanup in cleanups {
        cleanup();
    }
}
