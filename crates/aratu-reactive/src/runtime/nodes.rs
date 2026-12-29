use std::marker::PhantomData;

use super::{Compute, NONE, Runtime, Value};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub(crate) struct NodeId {
    pub(super) index: u32,
    pub(super) generation: u32,
    thread: StaysOnTheThreadOfTheApp,
}

// In another thread, which has a runtime of its own, the same number is another node. The compiler
// tells this name if a signal is sent there.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
struct StaysOnTheThreadOfTheApp(PhantomData<*const ()>);

impl NodeId {
    pub(super) const NONE: Self = Self::new(NONE, 0);

    pub(super) const fn new(index: u32, generation: u32) -> Self {
        Self {
            index,
            generation,
            thread: StaysOnTheThreadOfTheApp(PhantomData),
        }
    }

    pub(crate) fn to_bits(self) -> u64 {
        u64::from(self.generation) << 32 | u64::from(self.index)
    }

    pub(crate) fn from_bits(bits: u64) -> Self {
        Self::new(bits as u32, (bits >> 32) as u32)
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

// What it owns is in a column of its own, so that two of these fit in a line of the cache.
pub(super) struct Node {
    pub(super) value: Option<Value>,
    pub(super) compute: Option<Compute>,
    pub(super) deps: u32,
    pub(super) deps_tail: u32,
    pub(super) subs: u32,
    pub(super) subs_tail: u32,
    pub(super) generation: u32,
    pub(super) revision: u32,
    pub(super) alive: bool,
    pub(super) kind: Kind,
    pub(super) state: State,
    pub(super) mark: u8,
    #[cfg(feature = "hosted")]
    pub(super) app: u32,
}

const _: () = assert!(size_of::<Node>() == 64);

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
        #[cfg(feature = "hosted")]
        let app = self.apps.current;
        let fresh = |generation| Node {
            value,
            compute,
            deps: NONE,
            deps_tail: NONE,
            subs: NONE,
            subs_tail: NONE,
            generation,
            revision: 0,
            alive: true,
            kind,
            state,
            mark: 0,
            #[cfg(feature = "hosted")]
            app,
        };
        let id = if let Some(index) = self.free.pop() {
            let generation = self.nodes[index as usize].generation;
            self.nodes[index as usize] = fresh(generation);
            NodeId::new(index, generation)
        } else {
            self.nodes.push(fresh(0));
            NodeId::new(self.nodes.len() as u32 - 1, 0)
        };
        self.adopt(self.context.owner, id.index);
        id
    }
}
