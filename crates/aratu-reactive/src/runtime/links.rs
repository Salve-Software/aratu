//! Who read what: an edge for each, in the lists of both of its ends.

use super::nodes::{Kind, NodeId, State};
use super::{NONE, Runtime};

/// `observer` read `source`; the edge is on one's dependency list and the other's subscriber list.
#[derive(Clone, Copy)]
pub(super) struct Link {
    source: u32,
    pub(super) observer: u32,
    prev_dep: u32,
    next_dep: u32,
    prev_sub: u32,
    pub(super) next_sub: u32,
}

impl Runtime {
    /// Records that the running node read `source`, reusing the edge from the previous run.
    pub(super) fn track(&mut self, source: NodeId) {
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

    pub(super) fn unlink(&mut self, index: u32) {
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
    pub(super) fn purge(&mut self, observer: u32) {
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
    pub(super) fn dependency(&self, link: u32) -> (NodeId, u32) {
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

    pub(super) fn notify(&mut self, source: NodeId) {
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
    pub(super) fn effects_reading(&self, source: NodeId) -> Option<Vec<NodeId>> {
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
}
