//! Who owns what: a node ends with the one it was created in.

use std::any::TypeId;
use std::rc::Rc;

use super::nodes::{Kind, NodeId, State};
use super::{Cleanup, Compute, NONE, Runtime, Value};

// What a node had, dropped outside the runtime because its `Drop` can use it.
pub(super) type Released = (Option<Value>, Option<Compute>);

// The nodes of an owner are in a list, in the order in which they were created.
#[derive(Clone, Copy)]
pub(super) struct Family {
    owner: u32,
    first: u32,
    last: u32,
    before: u32,
    after: u32,
    has_cleanups_inside: bool,
    has_contexts: bool,
}

impl Family {
    const NONE: Self = Self {
        owner: NONE,
        first: NONE,
        last: NONE,
        before: NONE,
        after: NONE,
        has_cleanups_inside: false,
        has_contexts: false,
    };
}

impl Runtime {
    pub(super) fn holds_anything(&self, index: u32) -> bool {
        let family = &self.families[index as usize];
        family.first != NONE || family.has_cleanups_inside || family.has_contexts
    }

    pub(super) fn is_inside(&self, id: NodeId, owner: NodeId) -> bool {
        let own = |id: NodeId| self.node(id).map(|_| id.index);
        let (Some(mut at), Some(owner)) = (own(id), own(owner)) else {
            return false;
        };
        while at != NONE && at != owner {
            at = self.families[at as usize].owner;
        }
        at == owner
    }

    pub(super) fn adopt(&mut self, owner: NodeId, child: u32) {
        if child as usize == self.families.len() {
            self.families.push(Family::NONE);
        }
        if self.node(owner).is_none() {
            self.families[child as usize] = Family::NONE;
            return;
        }
        let family = &mut self.families[owner.index as usize];
        let before = std::mem::replace(&mut family.last, child);
        match before {
            NONE => family.first = child,
            before => self.families[before as usize].after = child,
        }
        self.families[child as usize] = Family {
            owner: owner.index,
            before,
            ..Family::NONE
        };
    }

    fn disown(&mut self, child: u32) {
        let Family {
            owner,
            before,
            after,
            ..
        } = self.families[child as usize];
        if owner == NONE {
            return;
        }
        match before {
            NONE => self.families[owner as usize].first = after,
            before => self.families[before as usize].after = after,
        }
        match after {
            NONE => self.families[owner as usize].last = before,
            after => self.families[after as usize].before = before,
        }
    }

    pub(super) fn add_cleanup_or_give_back(
        &mut self,
        id: NodeId,
        cleanup: Cleanup,
    ) -> Option<Cleanup> {
        if self.node(id).is_none() {
            return Some(cleanup);
        }
        self.cleanups.entry(id.index).or_default().push(cleanup);
        let mut at = id.index;
        while at != NONE {
            let family = &mut self.families[at as usize];
            if std::mem::replace(&mut family.has_cleanups_inside, true) {
                break;
            }
            at = family.owner;
        }
        None
    }

    pub(super) fn take_cleanups(&mut self, id: NodeId) -> Vec<Cleanup> {
        let mut cleanups = Vec::new();
        if self.node(id).is_some() {
            self.collect_cleanups(id.index, &mut cleanups);
        }
        cleanups
    }

    fn collect_cleanups(&mut self, index: u32, cleanups: &mut Vec<Cleanup>) {
        let family = &mut self.families[index as usize];
        if !std::mem::take(&mut family.has_cleanups_inside) {
            return;
        }
        let mut child = family.first;
        cleanups.extend(self.cleanups.remove(&index).into_iter().flatten());
        while child != NONE {
            self.collect_cleanups(child, cleanups);
            child = self.families[child as usize].after;
        }
    }

    pub(super) fn stop(&mut self, id: NodeId) {
        if self.node(id).is_some() {
            self.stop_effect(id.index);
        }
    }

    fn stop_effect(&mut self, index: u32) {
        let node = &mut self.nodes[index as usize];
        if node.kind == Kind::Effect {
            node.state = State::Clean;
            self.released.push((None, node.compute.take()));
            self.unlink_sources(index);
        }
    }

    pub(super) fn stop_owned(&mut self, id: NodeId) {
        if self.node(id).is_some() {
            self.stop_effects_in(id.index);
        }
    }

    fn stop_effects_in(&mut self, index: u32) {
        let mut child = self.families[index as usize].first;
        while child != NONE {
            self.stop_effect(child);
            self.stop_effects_in(child);
            child = self.families[child as usize].after;
        }
    }

    pub(super) fn release(&mut self, id: NodeId) {
        if self.node(id).is_some() {
            self.release_node(id.index);
        }
    }

    pub(super) fn release_owned(&mut self, id: NodeId) {
        if self.node(id).is_some() {
            self.release_children(id.index);
        }
    }

    fn release_children(&mut self, index: u32) {
        loop {
            let child = self.families[index as usize].first;
            if child == NONE {
                break;
            }
            self.release_node(child);
        }
    }

    fn release_node(&mut self, index: u32) {
        self.release_children(index);
        self.unlink_all(index);
        self.forget_contexts(index);
        self.disown(index);
        let node = &mut self.nodes[index as usize];
        node.alive = false;
        node.generation = node.generation.wrapping_add(1);
        self.released.push((node.value.take(), node.compute.take()));
        self.free.push(index);
        if self.context.observer.index == index {
            self.context.observer = NodeId::NONE;
        }
    }

    pub(super) fn freeze(&mut self, id: NodeId, kept: &[NodeId]) {
        if self.node(id).is_none() || kept.contains(&id) {
            return;
        }
        let node = &mut self.nodes[id.index as usize];
        node.state = State::Clean;
        self.released.push((None, node.compute.take()));
        let mut child = self.families[id.index as usize].first;
        while child != NONE {
            let generation = self.nodes[child as usize].generation;
            self.freeze(NodeId::new(child, generation), kept);
            child = self.families[child as usize].after;
        }
        self.unlink_sources(id.index);
    }

    pub(super) fn provide(&mut self, kind: TypeId, value: Value) {
        let owner = self.context.owner.index;
        if let Some(family) = self.families.get_mut(owner as usize) {
            family.has_contexts = true;
        }
        let provided = self.provided.entry(owner).or_default();
        provided.retain(|(known, _)| *known != kind);
        provided.push((kind, value));
    }

    pub(super) fn forget_contexts(&mut self, index: u32) {
        let family = &mut self.families[index as usize];
        if std::mem::take(&mut family.has_contexts) {
            let provided = self.provided.remove(&index).into_iter().flatten();
            let values = provided.map(|(_, value)| (Some(value), None));
            self.released.extend(values);
        }
    }

    pub(super) fn context(&self, kind: TypeId) -> Option<Value> {
        if self.provided.is_empty() {
            return None;
        }
        let mut at = self.context.owner.index;
        loop {
            let provided = self.provided.get(&at).into_iter().flatten();
            if let Some((_, value)) = provided.into_iter().find(|(known, _)| *known == kind) {
                return Some(Rc::clone(value));
            }
            if at == NONE {
                return None;
            }
            at = self.families[at as usize].owner;
        }
    }
}
