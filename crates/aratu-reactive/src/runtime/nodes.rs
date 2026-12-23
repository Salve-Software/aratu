use std::any::TypeId;
use std::rc::Rc;

use super::{Cleanup, Compute, NONE, Runtime, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeId {
    pub(super) index: u32,
    pub(super) generation: u32,
}

impl NodeId {
    pub(crate) fn to_bits(self) -> u64 {
        u64::from(self.generation) << 32 | u64::from(self.index)
    }

    pub(crate) fn from_bits(bits: u64) -> Self {
        Self {
            index: bits as u32,
            generation: (bits >> 32) as u32,
        }
    }
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum State {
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

pub(super) struct Node {
    pub(super) generation: u32,
    alive: bool,
    pub(super) kind: Kind,
    pub(super) state: State,
    pub(super) value: Option<Value>,
    pub(super) compute: Option<Compute>,
    pub(super) deps: u32,
    pub(super) deps_tail: u32,
    pub(super) subs: u32,
    pub(super) subs_tail: u32,
    pub(super) revision: u32,
    owner: u32,
    pub(super) owned: Vec<NodeId>,
    cleanups: Vec<Cleanup>,
    has_cleanups_inside: bool,
    has_contexts: bool,
}

// What a node had, dropped outside the runtime because its `Drop` can use it.
pub(super) type Released = (Option<Value>, Option<Compute>);

impl Runtime {
    pub(super) fn node(&self, id: NodeId) -> Option<&Node> {
        self.nodes
            .get(id.index as usize)
            .filter(|node| node.alive && node.generation == id.generation)
    }

    pub(super) fn node_mut(&mut self, id: NodeId) -> Option<&mut Node> {
        self.nodes
            .get_mut(id.index as usize)
            .filter(|node| node.alive && node.generation == id.generation)
    }

    pub(super) fn create(
        &mut self,
        kind: Kind,
        value: Option<Value>,
        compute: Option<Compute>,
    ) -> NodeId {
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
            has_cleanups_inside: false,
            has_contexts: false,
        };
        let id = if let Some(index) = self.free.pop() {
            let generation = self.nodes[index as usize].generation;
            self.nodes[index as usize] = fresh(generation);
            NodeId { index, generation }
        } else {
            self.nodes.push(fresh(0));
            NodeId {
                index: self.nodes.len() as u32 - 1,
                generation: 0,
            }
        };
        if let Some(owner) = self.owner {
            self.adopt(owner, id);
        }
        id
    }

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

    pub(super) fn add_cleanup(&mut self, id: NodeId, cleanup: Cleanup) {
        let Some(node) = self.node_mut(id) else {
            return;
        };
        node.cleanups.push(cleanup);
        let mut at = id.index;
        while at != NONE {
            let node = &mut self.nodes[at as usize];
            if std::mem::replace(&mut node.has_cleanups_inside, true) {
                return;
            }
            at = node.owner;
        }
    }

    pub(super) fn take_cleanups(&mut self, id: NodeId) -> Vec<Cleanup> {
        let mut cleanups = Vec::new();
        self.collect_cleanups(id, &mut cleanups);
        cleanups
    }

    fn collect_cleanups(&mut self, id: NodeId, cleanups: &mut Vec<Cleanup>) {
        let Some(node) = self.node_mut(id).filter(|node| node.has_cleanups_inside) else {
            return;
        };
        node.has_cleanups_inside = false;
        cleanups.append(&mut node.cleanups);
        let owned = std::mem::take(&mut node.owned);
        for child in &owned {
            self.collect_cleanups(*child, cleanups);
        }
        self.nodes[id.index as usize].owned = owned;
    }

    pub(super) fn holds_anything(&self, id: NodeId) -> bool {
        self.node(id).is_some_and(|node| {
            let is_empty = node.owned.is_empty();
            node.compute.is_some() && (!is_empty || node.has_cleanups_inside || node.has_contexts)
        })
    }

    pub(super) fn stop(&mut self, id: NodeId) {
        if let Some(node) = self.node_mut(id).filter(|node| node.kind == Kind::Effect) {
            let compute = node.compute.take();
            self.released.push((None, compute));
        }
    }

    pub(super) fn stop_owned(&mut self, id: NodeId) {
        let Some(node) = self.node_mut(id) else {
            return;
        };
        let owned = std::mem::take(&mut node.owned);
        for child in &owned {
            self.stop(*child);
            self.stop_owned(*child);
        }
        self.nodes[id.index as usize].owned = owned;
    }

    pub(super) fn release_owned(&mut self, id: NodeId) {
        let Some(node) = self.node_mut(id) else {
            return;
        };
        for child in std::mem::take(&mut node.owned) {
            self.release(child);
        }
    }

    pub(super) fn release(&mut self, id: NodeId) {
        if self.node(id).is_none() {
            return;
        }
        self.release_owned(id);
        let index = id.index as usize;
        while self.nodes[index].deps != NONE {
            self.unlink(self.nodes[index].deps);
        }
        while self.nodes[index].subs != NONE {
            self.unlink(self.nodes[index].subs);
        }
        self.forget_contexts(id);
        let node = &mut self.nodes[index];
        node.alive = false;
        node.generation = node.generation.wrapping_add(1);
        self.released.push((node.value.take(), node.compute.take()));
        self.free.push(id.index);
    }

    pub(super) fn freeze(&mut self, id: NodeId, kept: &[NodeId]) {
        let Some(node) = self.node_mut(id).filter(|_| !kept.contains(&id)) else {
            return;
        };
        node.state = State::Clean;
        let compute = node.compute.take();
        let owned = std::mem::take(&mut node.owned);
        self.released.push((None, compute));
        for child in &owned {
            self.freeze(*child, kept);
        }
        let index = id.index as usize;
        self.nodes[index].owned = owned;
        while self.nodes[index].deps != NONE {
            self.unlink(self.nodes[index].deps);
        }
    }

    pub(super) fn provide(&mut self, kind: TypeId, value: Value) {
        let owner = self.owner.map_or(NONE, |owner| owner.index);
        if let Some(node) = self.nodes.get_mut(owner as usize) {
            node.has_contexts = true;
        }
        let provided = self.contexts.entry(owner).or_default();
        provided.retain(|(known, _)| *known != kind);
        provided.push((kind, value));
    }

    pub(super) fn forget_contexts(&mut self, id: NodeId) {
        let node = self.node_mut(id);
        if node.is_some_and(|node| std::mem::take(&mut node.has_contexts)) {
            let provided = self.contexts.remove(&id.index).into_iter().flatten();
            let values = provided.map(|(_, value)| (Some(value), None));
            self.released.extend(values);
        }
    }

    pub(super) fn context(&self, kind: TypeId) -> Option<Value> {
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
}
