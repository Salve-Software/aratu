//! The nodes, what owns them, and what they lend.

use std::any::TypeId;
use std::rc::Rc;

use super::{Cleanup, Compute, NONE, Runtime, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeId {
    pub(super) index: u32,
    pub(super) generation: u32,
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
    pub(super) cleanups: Vec<Cleanup>,
}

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

    pub(super) fn release(&mut self, id: NodeId, cleanups: &mut Vec<Cleanup>) {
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
    pub(super) fn still(&mut self, id: NodeId, kept: &[NodeId]) {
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

    pub(super) fn provide(&mut self, kind: TypeId, value: Value) {
        let owner = self.owner.map_or(NONE, |owner| owner.index);
        let provided = self.contexts.entry(owner).or_default();
        provided.retain(|(known, _)| *known != kind);
        provided.push((kind, value));
    }

    /// The value of a type that the running node, or the nearest of its owners, provides.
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
