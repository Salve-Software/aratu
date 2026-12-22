//! Content that comes and leaves: what a `show` and an `each` hold, and doing what they want.

use std::rc::Rc;

use aratu_reactive::{Scope, Signal, scope, signal, unowned};
use aratu_scene::Scene;
use rustc_hash::{FxHashMap, FxHashSet};

use super::bindings::{Binding, bind};
use super::{Host, with};
use crate::animation::{spring, spring_then};
use crate::element::Element;
use crate::element::lists::KeyedList;
use crate::transition::Passage;

/// What a list or a region needs done outside the host, as it runs the app's code.
pub(super) enum Wanted {
    Index(Signal<usize>, usize),
    Row {
        pane: usize,
        index: usize,
        build: Rc<dyn Fn(Signal<usize>) -> Element>,
        owner: Option<Scope>,
        pinned: bool,
    },
    Enter {
        pane: usize,
        build: Rc<dyn Fn() -> Element>,
        owner: Option<Scope>,
        comes: bool,
    },
    Leave(Scope),
    Depart(Passage, usize),
    Insert {
        pane: usize,
        id: u32,
        build: Box<dyn FnOnce() -> Element>,
        owner: Option<Scope>,
        comes: bool,
    },
    Arrange(usize),
}

/// The children an `each` keeps, by id, and what is still to be done to them.
pub(super) struct Keyed {
    container: usize,
    fixed: Vec<usize>,
    mounted: FxHashMap<u32, (usize, Scope)>,
    wanted: Option<Vec<u32>>,
    settled: bool,
    builders: FxHashMap<u32, Box<dyn FnOnce() -> Element>>,
}

/// What a `show` holds: how to build its content, whether to, and what is mounted.
pub(super) struct Region {
    build: Rc<dyn Fn() -> Element>,
    wrapper: usize,
    wanted: bool,
    settled: bool,
    mounted: Option<(usize, Scope)>,
}

impl Keyed {
    /// Of a container with some children of its own, which stay ahead of the ones that come.
    pub(super) fn new(container: usize, fixed: Vec<usize>) -> Self {
        Self {
            container,
            fixed,
            mounted: FxHashMap::default(),
            wanted: None,
            settled: false,
            builders: FxHashMap::default(),
        }
    }
}

impl Region {
    pub(super) fn new(wrapper: usize, build: Rc<dyn Fn() -> Element>) -> Self {
        Self {
            build,
            wrapper,
            wanted: false,
            settled: false,
            mounted: None,
        }
    }
}

impl Host {
    /// A `show` wants its content mounted or not.
    pub(super) fn want(&mut self, pane: usize, wanted: bool) {
        if let Some(region) = &mut self.panes[pane].region {
            region.settled |= !wanted;
            self.due.regions |= region.wanted != wanted;
            region.wanted = wanted;
        }
    }

    /// Mounts a region's content, built in `scope`; `None` when it is no longer wanted.
    fn enter(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        content: Element,
        scope: Scope,
    ) -> Option<Vec<Binding>> {
        let region = self.panes[pane].region.as_mut()?;
        if !region.wanted || region.mounted.is_some() {
            return None;
        }
        let wrapper = region.wrapper;
        let mut bindings = Vec::new();
        self.panes.mounting = Some(scope);
        let child = self.add(scene, pane, content, Some(wrapper), &mut bindings);
        self.panes.mounting = None;
        if let Some(region) = &mut self.panes[pane].region {
            region.mounted = Some((child, scope));
        }
        self.hide(wrapper, false);
        self.touch(child);
        Some(bindings)
    }

    /// Lets a region's content go.
    fn leave(&mut self, scene: &mut Scene, pane: usize, wanted: &mut Vec<Wanted>) {
        let Some(region) = &mut self.panes[pane].region else {
            return;
        };
        let Some((child, scope)) = region.mounted.take() else {
            return;
        };
        let wrapper = region.wrapper;
        let container = self.nodes.tree.parent(wrapper).unwrap_or(wrapper);
        self.part_with(scene, (child, scope), container, wanted);
        self.hide(wrapper, true);
        self.touch(wrapper);
        for layer in self.panes[pane].layers.take_rest() {
            self.panes.of_layer.remove(&layer);
            scene.remove_layer(layer);
        }
        self.panes[pane].sealed = false;
    }

    /// An `each` has its list as it should be now.
    pub(super) fn want_list(&mut self, pane: usize, list: KeyedList) {
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let mut wanted = Vec::with_capacity(list.len());
        for (id, build) in list {
            wanted.push(id);
            if let Some(build) = build {
                keyed.builders.insert(id, build);
            }
        }
        keyed.wanted = Some(wanted);
        self.due.regions = true;
    }

    /// Mounts a child of a keyed list, built in `scope`, as the container's last for now.
    fn insert(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        id: u32,
        child: Element,
        scope: Scope,
    ) -> Vec<Binding> {
        let mut bindings = Vec::new();
        let Some(container) = self.panes[pane].keyed.as_ref().map(|keyed| keyed.container) else {
            return bindings;
        };
        self.panes.mounting = Some(scope);
        let node = self.add(scene, pane, child, Some(container), &mut bindings);
        self.panes.mounting = None;
        if let Some(keyed) = &mut self.panes[pane].keyed {
            keyed.mounted.insert(id, (node, scope));
        }
        self.touch(node);
        self.due.layout = true;
        bindings
    }

    /// Puts a keyed list's children in the order its list has them.
    fn arrange(&mut self, pane: usize) {
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let Some(wanted) = keyed.wanted.take() else {
            return;
        };
        let container = keyed.container;
        let listed = wanted.iter().filter_map(|id| keyed.mounted.get(id));
        let listed = listed.map(|(node, _)| *node);
        let nodes = keyed.fixed.iter().copied().chain(listed);
        self.nodes.tree.set_children(container, nodes);
        keyed.builders.clear();
        self.touch(container);
        self.due.layout = true;
    }

    /// Unmounts the children whose keys left a keyed list, and asks for the ones that are new.
    fn settle_list(&mut self, scene: &mut Scene, pane: usize, wanted: &mut Vec<Wanted>) {
        let owner = self.panes[pane].owner;
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let Some(list) = &keyed.wanted else {
            return;
        };
        let comes = std::mem::replace(&mut keyed.settled, true);
        let kept: FxHashSet<u32> = list.iter().copied().collect();
        let gone: Vec<u32> = keyed
            .mounted
            .keys()
            .copied()
            .filter(|id| !kept.contains(id))
            .collect();
        let mut removed = Vec::with_capacity(gone.len());
        for id in gone {
            if let Some(child) = keyed.mounted.remove(&id) {
                removed.push(child);
            }
        }
        for id in list {
            if !keyed.mounted.contains_key(id)
                && let Some(build) = keyed.builders.remove(id)
            {
                wanted.push(Wanted::Insert {
                    pane,
                    id: *id,
                    build,
                    owner,
                    comes,
                });
            }
        }
        wanted.push(Wanted::Arrange(pane));
        let container = keyed.container;
        for child in removed {
            self.part_with(scene, child, container, wanted);
        }
    }

    /// Trims lists that got shorter, and finds what `show` and `each` have to mount and unmount.
    pub(super) fn settle_regions(&mut self, scene: &mut Scene, wanted: &mut Vec<Wanted>) {
        self.due.regions = false;
        let shrinking: Vec<_> = self
            .panes
            .order
            .iter()
            .copied()
            .filter(|&pane| self.panes[pane].rows.as_ref().is_some_and(|rows| rows.trim))
            .collect();
        for pane in shrinking {
            self.trim_rows(scene, pane, wanted);
        }
        self.settle_keys(scene, wanted);
        let mut leaving = Vec::new();
        for &index in &self.panes.order {
            let Some(region) = &self.panes[index].region else {
                continue;
            };
            match (region.wanted, region.mounted) {
                (true, None) => wanted.push(Wanted::Enter {
                    pane: index,
                    build: Rc::clone(&region.build),
                    owner: self.panes[index].owner,
                    comes: region.settled,
                }),
                (false, Some(_)) => leaving.push(index),
                _ => {}
            }
        }
        for pane in leaving {
            if self.panes.order.contains(&pane) {
                self.leave(scene, pane, wanted);
            }
        }
        for pane in &mut self.panes.all {
            if let Some(region) = &mut pane.region {
                region.settled = true;
            }
        }
        let listed: Vec<usize> = self
            .panes
            .order
            .iter()
            .copied()
            .filter(|index| {
                let keyed = &self.panes[*index].keyed;
                keyed.as_ref().is_some_and(|keyed| keyed.wanted.is_some())
            })
            .collect();
        for pane in listed {
            self.settle_list(scene, pane, wanted);
        }
        self.clear_departed(scene, wanted);
    }
}

/// Does what the host finds wanted, outside of it, as it runs the app's code; `true` for something.
pub(super) fn mount_wanted(
    scene: &mut Scene,
    find: impl FnOnce(&mut Host, &mut Scene, &mut Vec<Wanted>),
) -> bool {
    let mut wanted = with(|host| {
        let mut wanted = std::mem::take(&mut host.lists.scratch.wanted);
        find(host, scene, &mut wanted);
        wanted
    });
    let changed = !wanted.is_empty();
    for wanted in wanted.drain(..) {
        match wanted {
            Wanted::Index(index, shows) => index.set(shows),
            Wanted::Row {
                pane,
                index,
                build,
                owner,
                pinned,
            } => {
                let build_row = || {
                    scope(|| {
                        let shown = signal(index);
                        (shown, build(shown))
                    })
                };
                let (scope, (shown, row)) = match owner {
                    Some(owner) => owner.run(build_row),
                    None => unowned(build_row),
                };
                let bindings = with(|host| match pinned {
                    true => host.add_pin(scene, pane, row, shown, index, scope),
                    false => host.add_row(scene, pane, row, shown, index, scope),
                });
                scope.run(|| bind(bindings));
            }
            Wanted::Enter {
                pane,
                build,
                owner,
                comes,
            } => {
                let (content, element) = match owner {
                    Some(owner) => owner.run(|| scope(|| build())),
                    None => unowned(|| scope(|| build())),
                };
                let passage = element.passage().filter(|_| comes);
                match with(|host| host.enter(scene, pane, element, content)) {
                    Some(bindings) => come(passage, || content.run(|| bind(bindings))),
                    None => content.dispose(),
                }
            }
            Wanted::Leave(content) => content.dispose(),
            Wanted::Depart(Passage { away, model }, node) => {
                spring_then(away, 1.0, None, model, move || {
                    with(|host| host.depart(node));
                });
            }
            Wanted::Insert {
                pane,
                id,
                build,
                owner,
                comes,
            } => {
                let (content, element) = match owner {
                    Some(owner) => owner.run(|| scope(build)),
                    None => unowned(|| scope(build)),
                };
                let passage = element.passage().filter(|_| comes);
                let bindings = with(|host| host.insert(scene, pane, id, element, content));
                come(passage, || content.run(|| bind(bindings)));
            }
            Wanted::Arrange(pane) => with(|host| host.arrange(pane)),
        }
    }
    with(|host| {
        if wanted.capacity() > host.lists.scratch.wanted.capacity() {
            host.lists.scratch.wanted = wanted;
        }
    });
    changed
}

/// Mounts content away from its place, and sends it there.
fn come(passage: Option<Passage>, mount: impl FnOnce()) {
    if let Some(Passage { away, .. }) = passage {
        away.set(1.0);
    }
    mount();
    if let Some(Passage { away, model }) = passage {
        spring(away, 0.0, model);
    }
}
