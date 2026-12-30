//! The dynamic children of `show` and `each`.

use std::rc::Rc;

use aratu_reactive::{Scope, Signal, describing, scope, signal, unowned};
use aratu_scene::Scene;
use rustc_hash::{FxHashMap, FxHashSet};

use super::another_item::coming_by_scrolling;
use super::bindings::{Binding, bind};
use super::pinned::Sticky;
use super::{Host, with};
use crate::element::Element;
use crate::element::lists::KeyedList;
use crate::transition::TransitionState;

pub(super) enum DeferredWork {
    Index(Signal<usize>, usize),
    Row {
        pane: usize,
        index: usize,
        build: Rc<dyn Fn(Signal<usize>) -> Element>,
        owner: Option<Scope>,
        sticky: Option<&'static Sticky>,
        comes_with_the_list: bool,
    },
    Enter {
        pane: usize,
        build: Rc<dyn Fn() -> Element>,
        owner: Option<Scope>,
        animates: bool,
    },
    Dispose(Scope),
    Bind(Scope, Vec<Binding>),
    Insert {
        pane: usize,
        id: u64,
        build: Box<dyn FnOnce() -> Element>,
        owner: Option<Scope>,
        animates: bool,
    },
    Reorder(usize),
}

pub(super) struct KeyedChildren {
    pub(super) container: usize,
    static_children: Vec<usize>,
    mounted: FxHashMap<u64, (usize, Scope)>,
    new_order: Option<Vec<u64>>,
    settled: bool,
    builders: FxHashMap<u64, Box<dyn FnOnce() -> Element>>,
}

pub(super) struct ShowRegion {
    build: Rc<dyn Fn() -> Element>,
    pub(super) wrapper: usize,
    is_shown: bool,
    is_hidden: bool,
    settled: bool,
    mounted: Option<(usize, Scope)>,
}

impl KeyedChildren {
    pub(super) fn new(container: usize, static_children: Vec<usize>) -> Self {
        Self {
            container,
            static_children,
            mounted: FxHashMap::default(),
            new_order: None,
            settled: false,
            builders: FxHashMap::default(),
        }
    }

    pub(super) fn is_static(&self, child: usize) -> bool {
        self.static_children.contains(&child)
    }
}

impl ShowRegion {
    pub(super) fn new(wrapper: usize, build: Rc<dyn Fn() -> Element>, is_hidden: bool) -> Self {
        Self {
            build,
            wrapper,
            is_shown: false,
            is_hidden,
            settled: false,
            mounted: None,
        }
    }

    // Returns whether it is empty.
    pub(super) fn hide(&mut self, is_hidden: bool) -> bool {
        self.is_hidden = is_hidden;
        self.mounted.is_none()
    }
}

impl Host {
    pub(super) fn set_shown(&mut self, pane: usize, is_shown: bool) {
        if let Some(region) = &mut self.panes[pane].region {
            region.settled |= !is_shown;
            self.pending.regions |= region.is_shown != is_shown;
            region.is_shown = is_shown;
        }
    }

    pub(super) fn renew_region(&mut self, pane: usize, build: Rc<dyn Fn() -> Element>) {
        if let Some(region) = &mut self.panes[pane].region {
            region.build = build;
        }
    }

    fn mount_region(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        child: usize,
        scope: Scope,
    ) -> Option<Vec<Binding>> {
        let region = self.panes[pane].region.as_mut();
        let is_open = |region: &&mut Box<ShowRegion>| region.is_shown && region.mounted.is_none();
        let Some(region) = region.filter(is_open) else {
            self.free_linked_drafts(child);
            return None;
        };
        let wrapper = region.wrapper;
        self.raise_overlay(scene, wrapper);
        self.raise_shown(wrapper, child);
        self.panes.mounting = Some(scope);
        let bindings = self.mount_draft(scene, pane, child, Some(wrapper));
        self.panes.mounting = None;
        self.join_around(child);
        if let Some(region) = &mut self.panes[pane].region {
            region.mounted = Some((child, scope));
            let is_hidden = region.is_hidden;
            self.hide(wrapper, is_hidden);
        }
        self.pending.layout = true;
        self.touch(child);
        Some(bindings)
    }

    pub(super) fn join_around(&mut self, mut changed: usize) {
        while let Some(around) = self.nodes.tree.follow_child(changed) {
            changed = around;
        }
    }

    pub(super) fn join_anew(&mut self, container: usize) {
        if self.nodes.tree.follow_children(container) {
            self.join_around(container);
        }
    }

    fn unmount_region(&mut self, scene: &mut Scene, pane: usize, work: &mut Vec<DeferredWork>) {
        let Some(region) = &mut self.panes[pane].region else {
            return;
        };
        let Some((child, scope)) = region.mounted.take() else {
            return;
        };
        let (wrapper, is_hidden) = (region.wrapper, region.is_hidden);
        let container = self.nodes.tree.parent(wrapper).unwrap_or(wrapper);
        self.remove_or_exit(scene, (child, scope), container, work);
        self.hide(wrapper, is_hidden);
        self.touch(wrapper);
        self.wait_again(scene, pane);
    }

    pub(super) fn set_list(&mut self, pane: usize, list: KeyedList) {
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let mut order = Vec::with_capacity(list.len());
        for (id, build) in list {
            order.push(id);
            if let Some(build) = build {
                keyed.builders.insert(id, build);
            }
        }
        keyed.new_order = Some(order);
        self.pending.regions = true;
    }

    fn insert_child(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        id: u64,
        node: usize,
        scope: Scope,
    ) -> Vec<Binding> {
        let Some(container) = self.panes[pane].keyed.as_ref().map(|keyed| keyed.container) else {
            self.free_linked_drafts(node);
            return Vec::new();
        };
        self.raise_newcomer(container, node);
        self.panes.mounting = Some(scope);
        let bindings = self.mount_draft(scene, pane, node, Some(container));
        self.panes.mounting = None;
        if let Some(keyed) = &mut self.panes[pane].keyed {
            keyed.mounted.insert(id, (node, scope));
        }
        self.touch(node);
        self.pending.layout = true;
        bindings
    }

    fn reorder_children(&mut self, scene: &mut Scene, pane: usize) {
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let Some(order) = keyed.new_order.take() else {
            return;
        };
        let container = keyed.container;
        let listed = order.iter().filter_map(|id| keyed.mounted.get(id));
        let listed = listed.map(|(node, _)| *node);
        let listed = listed.filter(|node| self.overlays.owner(*node).is_none());
        let tree = &self.nodes.tree;
        let shape = tree.first_child(container);
        let shape = shape.filter(|first| self.masks.holds(*first));
        let is_there = |child: &usize| tree.parent(*child) == Some(container);
        let fixed = keyed.static_children.iter().copied().filter(is_there);
        let children: Vec<usize> = (shape.into_iter().chain(fixed)).chain(listed).collect();
        self.nodes.tree.set_children(container, children);
        keyed.builders.clear();
        self.join_anew(container);
        if self.drafts.has_covers(container) {
            self.raise_relative_children(container);
        }
        self.note_moved_elements();
        self.stack_children(scene, pane, container);
        if let Some(overlay) = self.overlay_around(pane) {
            self.floats.note_change_in(overlay);
        }
        self.touch(container);
        self.pending.layout = true;
    }

    pub(super) fn stack_children(&mut self, scene: &mut Scene, pane: usize, container: usize) {
        let children = self.nodes.tree.children(container);
        let panes: Vec<usize> = children
            .filter_map(|child| self.panes.moved.get(child))
            .collect();
        for pane in &panes {
            self.first_layer(scene, *pane);
        }
        if !panes.is_empty() {
            let mut inside = self.layers_by_pane(scene, pane);
            let groups = panes.iter().filter_map(|pane| inside.remove(pane));
            self.arrange_layers(scene, pane, &groups.collect::<Vec<_>>());
        }
    }

    fn update_list(&mut self, scene: &mut Scene, pane: usize, work: &mut Vec<DeferredWork>) {
        let owner = self.panes[pane].owner;
        let container = self.panes[pane].keyed.as_ref();
        let container = container.map(|keyed| keyed.container);
        let is_of_another_item = container.is_some_and(|node| self.is_of_another_item(node));
        let Some(keyed) = &mut self.panes[pane].keyed else {
            return;
        };
        let Some(list) = &keyed.new_order else {
            return;
        };
        let animates = std::mem::replace(&mut keyed.settled, true) && !is_of_another_item;
        let ids: FxHashSet<u64> = list.iter().copied().collect();
        let removed_ids: Vec<u64> = keyed
            .mounted
            .keys()
            .copied()
            .filter(|id| !ids.contains(id))
            .collect();
        let mut removed = Vec::with_capacity(removed_ids.len());
        for id in removed_ids {
            if let Some(child) = keyed.mounted.remove(&id) {
                removed.push(child);
            }
        }
        for id in list {
            if !keyed.mounted.contains_key(id)
                && let Some(build) = keyed.builders.remove(id)
            {
                work.push(DeferredWork::Insert {
                    pane,
                    id: *id,
                    build,
                    owner,
                    animates,
                });
            }
        }
        work.push(DeferredWork::Reorder(pane));
        let container = keyed.container;
        for child in removed {
            self.remove_or_exit(scene, child, container, work);
        }
    }

    pub(super) fn update_regions(&mut self, scene: &mut Scene, work: &mut Vec<DeferredWork>) {
        self.pending.regions = false;
        let shrinking: Vec<_> = self
            .panes
            .order
            .iter()
            .copied()
            .filter(|&pane| self.panes[pane].rows.as_ref().is_some_and(|rows| rows.trim))
            .collect();
        for pane in shrinking {
            self.trim_rows(scene, pane, work);
        }
        self.apply_list_changes(scene, work);
        let mut leaving = Vec::new();
        for &index in &self.panes.order {
            let Some(region) = &self.panes[index].region else {
                continue;
            };
            match (region.is_shown, region.mounted) {
                (true, None) => work.push(DeferredWork::Enter {
                    pane: index,
                    build: Rc::clone(&region.build),
                    owner: self.panes[index].owner,
                    animates: region.settled && !self.is_of_another_item(region.wrapper),
                }),
                (false, Some(_)) => leaving.push(index),
                _ => {}
            }
        }
        for pane in leaving {
            if self.panes.order.contains(&pane) {
                self.unmount_region(scene, pane, work);
            }
        }
        for pane in &mut self.panes.all {
            if let Some(region) = &mut pane.region {
                region.settled = true;
            }
        }
        let changed: Vec<usize> = self
            .panes
            .order
            .iter()
            .copied()
            .filter(|index| {
                let keyed = &self.panes[*index].keyed;
                keyed
                    .as_ref()
                    .is_some_and(|keyed| keyed.new_order.is_some())
            })
            .collect();
        for pane in changed {
            self.update_list(scene, pane, work);
        }
        self.remove_exited(scene, work);
    }
}

pub(super) fn run_deferred(
    scene: &mut Scene,
    find: impl FnOnce(&mut Host, &mut Scene, &mut Vec<DeferredWork>),
) -> bool {
    let found = with(|host| {
        let mut work = std::mem::take(&mut host.lists.scratch.deferred);
        find(host, scene, &mut work);
        if work.is_empty() {
            host.lists.scratch.deferred = work;
            return None;
        }
        Some(work)
    });
    let Some(work) = found else { return false };
    do_deferred(scene, work);
    true
}

fn do_deferred(scene: &mut Scene, mut work: Vec<DeferredWork>) {
    for work in work.drain(..) {
        match work {
            DeferredWork::Index(index, shows) => index.set(shows),
            DeferredWork::Row {
                pane,
                index,
                build,
                owner,
                sticky,
                comes_with_the_list,
            } => {
                let build_row = || {
                    scope(|| {
                        let shown = signal(index);
                        (shown, describing(|| build(shown)))
                    })
                };
                let build_row = || match owner {
                    Some(owner) => owner.run(build_row),
                    None => unowned(build_row),
                };
                let (scope, (shown, row)) = if comes_with_the_list {
                    build_row()
                } else {
                    coming_by_scrolling(build_row)
                };
                let row = match sticky {
                    Some(sticky) => (sticky.copy)(row),
                    None => row,
                };
                let row = row.into_draft();
                let bindings = with(|host| match sticky {
                    Some(sticky) => (sticky.add)(host, scene, pane, row, shown, index, scope),
                    None => host.add_row(scene, pane, row, shown, index, scope),
                });
                scope.run(|| bind(bindings));
            }
            DeferredWork::Enter {
                pane,
                build,
                owner,
                animates,
            } => {
                let (content, element) = match owner {
                    Some(owner) => owner.run(|| scope(|| describing(&*build))),
                    None => unowned(|| scope(|| describing(&*build))),
                };
                let transition = element.transition_state().filter(|_| animates);
                let element = element.into_draft();
                match with(|host| host.mount_region(scene, pane, element, content)) {
                    Some(bindings) => mount_entering(transition, || content.run(|| bind(bindings))),
                    None => content.dispose(),
                }
            }
            DeferredWork::Dispose(content) => content.dispose(),
            DeferredWork::Bind(scope, bindings) => scope.run(|| bind(bindings)),
            DeferredWork::Insert {
                pane,
                id,
                build,
                owner,
                animates,
            } => {
                let (content, element) = match owner {
                    Some(owner) => owner.run(|| scope(|| describing(build))),
                    None => unowned(|| scope(|| describing(build))),
                };
                let transition = element.transition_state().filter(|_| animates);
                let element = element.into_draft();
                let bindings = with(|host| host.insert_child(scene, pane, id, element, content));
                mount_entering(transition, || content.run(|| bind(bindings)));
            }
            DeferredWork::Reorder(pane) => with(|host| host.reorder_children(scene, pane)),
        }
    }
    with(|host| {
        if work.capacity() > host.lists.scratch.deferred.capacity() {
            host.lists.scratch.deferred = work;
        }
    });
}

fn mount_entering(transition: Option<TransitionState>, mount: impl FnOnce()) {
    if let Some(transition) = transition {
        transition.away.set(1.0);
    }
    mount();
    with(|host| host.exits.entering.extend(transition));
}
