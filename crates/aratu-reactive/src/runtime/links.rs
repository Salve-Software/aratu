//! Edges between sources and observers, in two intrusive linked lists.

use super::nodes::{Kind, NodeId, State};
use super::{NONE, Runtime};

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
    #[inline]
    pub(super) fn track(&mut self, source: u32) {
        let observer = self.context.observer.index;
        if observer == NONE || observer == source {
            return;
        }
        let node = &mut self.nodes[observer as usize];
        let tail = node.deps_tail;
        let next = if tail == NONE {
            node.deps
        } else {
            let tail = &self.links[tail as usize];
            if tail.source == source {
                return;
            }
            tail.next_dep
        };
        if next != NONE && self.links[next as usize].source == source {
            node.deps_tail = next;
        } else {
            self.add_link(source, observer, [tail, next]);
        }
    }

    #[cold]
    fn add_link(&mut self, source: u32, observer: u32, [tail, next]: [u32; 2]) {
        let prev_sub = self.nodes[source as usize].subs_tail;
        let link = Link {
            source,
            observer,
            prev_dep: tail,
            next_dep: next,
            prev_sub,
            next_sub: NONE,
        };
        let link = if let Some(index) = self.free_links.pop() {
            self.links[index as usize] = link;
            index
        } else {
            self.links.push(link);
            self.links.len() as u32 - 1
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

    pub(super) fn unlink_sources(&mut self, index: u32) {
        while self.nodes[index as usize].deps != NONE {
            self.unlink(self.nodes[index as usize].deps);
        }
    }

    pub(super) fn unlink_all(&mut self, index: u32) {
        self.unlink_sources(index);
        while self.nodes[index as usize].subs != NONE {
            self.unlink(self.nodes[index as usize].subs);
        }
    }

    pub(super) fn drop_stale_links(&mut self, observer: u32) {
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

    pub(super) fn mark_readers_dirty(&mut self, source: u32) {
        let mut link = self.nodes[source as usize].subs;
        while link != NONE {
            let Link {
                observer, next_sub, ..
            } = self.links[link as usize];
            self.nodes[observer as usize].state = State::Dirty;
            link = next_sub;
        }
    }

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

    pub(super) fn notify(&mut self, source: u32) {
        let mut link = self.nodes[source as usize].subs;
        while link != NONE {
            let Link {
                observer, next_sub, ..
            } = self.links[link as usize];
            if self.mark(observer, State::Dirty) {
                self.mark_readers(observer);
            }
            link = next_sub;
        }
    }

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

    fn mark_readers(&mut self, index: u32) {
        let subs = self.nodes[index as usize].subs;
        if subs == NONE {
            return;
        }
        let mut walk = std::mem::take(&mut self.walk);
        walk.push(subs);
        while let Some(link) = walk.pop() {
            let Link {
                observer, next_sub, ..
            } = self.links[link as usize];
            if next_sub != NONE {
                walk.push(next_sub);
            }
            let subs = self.nodes[observer as usize].subs;
            if self.mark(observer, State::Check) && subs != NONE {
                walk.push(subs);
            }
        }
        self.walk = walk;
    }

    fn mark(&mut self, index: u32, state: State) -> bool {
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
