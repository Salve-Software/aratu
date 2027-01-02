//! Elements that are put, changed and taken out by hand, through a `Node`. The tree changes at once,
//! and the scene with the next flush.

mod aside;
pub(super) mod describing;
pub(super) mod following;
mod looks;
mod masking;
mod overlays;
mod placing;
pub(super) mod poses;
mod scopes;

use std::rc::Rc;

use aratu_layout::{Arrange, Style};
use aratu_reactive::{Scope, scope, unowned};
use aratu_scene::{QuadStyle, Radii, Rect, Rgba, Scene};
use rustc_hash::FxHashMap;

use super::baking::pose_as_shown;
use super::bindings::{Binding, Motion, Pose, bind};
use super::dynamic::DeferredWork;
use super::nodes::{NodeRef, ROOT};
use super::templates::Mold;
use super::{Host, read, with};
use crate::element::content::NO_CHILDREN;
use crate::element::props::Prop;
use crate::element::{Element, blank};
use aside::Aside;
use describing::Renewal;
use following::{Following, Painted, paint_part};
use poses::Stance;

#[derive(Default)]
pub(super) struct Edits {
    pub(super) app: Option<Scope>,
    arriving: Vec<NodeRef>,
    has_new_sizes: bool,
    leaving: Vec<NodeRef>,
    unboxed: Vec<NodeRef>,
    lined: Vec<(NodeRef, QuadStyle)>,
    posed: Vec<NodeRef>,
    stances: FxHashMap<usize, Stance>,
    floated: Vec<NodeRef>,
    pub(super) carried: Vec<NodeRef>,
    stacked: Vec<NodeRef>,
    reordered: Vec<NodeRef>,
    renewed: Vec<NodeRef>,
    renewals: FxHashMap<usize, Renewal>,
    pub(super) aside: Aside,
    overlays: FxHashMap<usize, usize>,
    pub(super) has_nodes: bool,
    pub(super) scopes: FxHashMap<usize, Scope>,
    own_scopes: FxHashMap<usize, Scope>,
    ended: Vec<Scope>,
    following: Following,
}

impl Edits {
    pub(super) fn are_pending(&self) -> bool {
        let changed = [&self.renewed, &self.unboxed, &self.posed, &self.floated];
        let placed = [&self.arriving, &self.leaving, &self.carried, &self.stacked];
        let mut nodes = changed.iter().chain(&placed);
        let is_ordered = self.lined.is_empty() && self.reordered.is_empty();
        !is_ordered || nodes.any(|nodes| !nodes.is_empty()) || !self.ended.is_empty()
    }

    pub(super) fn float_later(&mut self, node: NodeRef) {
        self.floated.push(node);
    }
}

impl Host {
    pub(super) fn forget_edits(&mut self, node: usize) {
        if self.edits.has_nodes {
            self.forget_edits_of(node);
        }
    }

    #[inline(never)]
    fn forget_edits_of(&mut self, node: usize) {
        let scopes = [&mut self.edits.scopes, &mut self.edits.own_scopes];
        let ended = scopes.into_iter().filter_map(|scopes| scopes.remove(&node));
        self.edits.ended.extend(ended);
        self.forget_what_it_follows(node);
        self.edits.stances.remove(&node);
        self.edits.renewals.remove(&node);
        self.edits.aside.forget(node);
        self.edits.overlays.remove(&node);
    }

    pub(super) fn end_scope(&mut self, scope: Scope) {
        self.edits.ended.push(scope);
    }

    // The text that a field shows until the new one that it was described with does.
    pub(super) fn words_to_leave(&self, node: usize) -> Option<usize> {
        let words = self.edits.renewals.get(&node)?.words()?;
        Some(words.old)
    }

    fn live(&self, target: NodeRef) -> Option<usize> {
        self.is_alive(target).then_some(target.node)
    }

    fn put(&mut self, parent: NodeRef, child: NodeRef, next: Option<NodeRef>) {
        let parent = self.shown_by(parent);
        let (Some(parent), Some(node)) = (self.live(parent), self.live(child)) else {
            return;
        };
        let next = next.and_then(|next| self.live(next));
        self.expect_a_place(parent, node, next);
        self.put_in(parent, child, next);
    }

    fn put_in(&mut self, parent: usize, child: NodeRef, next: Option<usize>) {
        let node = child.node;
        self.edits.has_new_sizes = true;
        let was_in = self.nodes.tree.parent(node);
        self.nodes.tree.detach(node);
        match next {
            Some(next) => self.nodes.tree.insert_before(next, node),
            None => self.nodes.tree.append(parent, node),
        }
        self.reorder_around(node);
        if self.nodes.tree.goes_by_children(parent) {
            self.join_around(node);
        }
        if let Some(before) = was_in.filter(|_| self.nodes.tree.may_cover(node)) {
            self.raise_later(before);
        }
        if !(self.drafts.is_waiting(node) && self.drafts.is_waiting(parent)) {
            self.note_put(parent, child, was_in);
        }
        if let Some(before) = was_in {
            self.join_anew(before);
            self.take_out_if_empty_shape(before);
        }
    }

    // A cover is under what is relative and comes after it.
    fn reorder_around(&mut self, node: usize) {
        let Some(parent) = self.nodes.tree.parent(node) else {
            return;
        };
        let may_cover = self.nodes.tree.may_cover(node);
        let has_covers = may_cover || self.drafts.has_covers(parent);
        self.drafts.set_has_covers(parent, has_covers);
        let may_rise = has_covers && self.nodes.tree.is_relative(node);
        if may_cover || may_rise || self.drafts.is_raised(node) {
            self.raise_later(parent);
        }
    }

    fn raise_later(&mut self, parent: usize) {
        let is_in_place = |around: &usize| !self.is_shown_at_times(*around);
        let parent = self.ancestors(Some(parent)).find(is_in_place);
        if let Some(parent) = parent.filter(|parent| !self.drafts.is_waiting(*parent)) {
            self.edits.reordered.push(self.node_ref(parent));
        }
    }

    fn note_put(&mut self, parent: usize, child: NodeRef, was_in: Option<usize>) {
        let changed = if self.drafts.is_waiting(child.node) {
            &mut self.edits.arriving
        } else if was_in == Some(parent) {
            &mut self.edits.stacked
        } else {
            &mut self.edits.carried
        };
        changed.push(child);
        self.touch(child.node);
        self.touch(parent);
        if let Some(before) = was_in {
            self.touch(before);
        }
        self.pending.layout = true;
    }

    fn expect_a_place(&self, parent: usize, node: usize, next: Option<usize>) {
        self.expect_no_promise(node);
        assert!(self.labels.of_node.get(parent).is_none(), "{NO_CHILDREN}");
        assert!(
            !self.has_children_of_its_own(parent),
            "what is in a list, in `show` or in `each` is its own"
        );
        assert!(
            next.is_none_or(|next| next != node && self.nodes.tree.parent(next) == Some(parent)),
            "an element goes before another of the same parent"
        );
        let has_children = self.nodes.tree.first_child(node).is_some();
        assert!(
            parent != node && !(has_children && self.is_within(parent, node)),
            "an element does not go inside itself"
        );
    }

    fn has_children_of_its_own(&self, node: usize) -> bool {
        if self.drafts.is_waiting(node) {
            return self.drafts.has_children_of_its_own(node);
        }
        let has_rows = |pane: usize| self.panes[pane].rows.is_some();
        self.panes.of_node.get(node).is_some_and(has_rows) || self.hides_when_empty(node)
    }

    pub(super) fn is_shown_at_times(&self, node: usize) -> bool {
        if self.drafts.is_waiting(node) {
            let rare = self.drafts.rare(node);
            return rare.is_some_and(|rare| rare.show.is_some());
        }
        let is_region = |pane: usize| self.panes[pane].region.is_some();
        self.panes.of_node.get(node).is_some_and(is_region)
    }

    pub(super) fn hides_when_empty(&self, node: usize) -> bool {
        if self.drafts.is_waiting(node) {
            return self.drafts.hides_when_empty(node);
        }
        self.panes.of_node.get(node).is_some_and(|pane| {
            let pane = &self.panes[pane];
            pane.region.is_some() || pane.keyed.is_some()
        })
    }

    fn take_out(&mut self, target: NodeRef) {
        let Some(node) = self.live(target) else {
            return;
        };
        assert!(node != ROOT, "the root of the app stays");
        self.expect_no_promise(node);
        let parent = self.nodes.tree.parent(node);
        if let Some(parent) = parent.filter(|_| self.nodes.tree.may_cover(node)) {
            self.raise_later(parent);
        }
        self.nodes.tree.detach(node);
        if self.drafts.is_waiting(node) {
            for shown in self.outermost(node, |it| !self.drafts.is_waiting(it)) {
                self.nodes.tree.detach(shown);
                self.edits.leaving.push(self.node_ref(shown));
            }
            self.free_drafts(vec![node]);
        } else {
            self.edits.leaving.push(target);
        }
        if let Some(parent) = parent.filter(|parent| !self.drafts.is_waiting(*parent)) {
            self.touch(parent);
            self.pending.layout = true;
        }
        if let Some(parent) = parent {
            self.join_anew(parent);
            self.take_out_if_empty_shape(parent);
        }
    }

    // Takes a node from where it is, for an element that is given to another later.
    pub(super) fn promise(&mut self, target: NodeRef) -> Option<usize> {
        let node = self.live(target)?;
        assert!(node != ROOT, "the root of the app stays");
        self.expect_no_promise(node);
        if let Some(parent) = self.nodes.tree.parent(node) {
            if self.nodes.tree.may_cover(node) {
                self.raise_later(parent);
            }
            self.touch(parent);
            self.nodes.tree.detach(node);
            self.take_out_if_empty_shape(parent);
        }
        self.drafts.promised.push(node);
        if !(self.drafts.is_waiting(node) || self.edits.aside.holds(node)) {
            self.edits.carried.push(target);
            self.pending.layout = true;
        }
        Some(node)
    }

    fn expect_no_promise(&self, node: usize) {
        assert!(
            !self.drafts.promised.contains(&node),
            "a node is in one place, and an element that is not there yet was described with it"
        );
    }

    // What moved out of an element that leaves is painted there until it is carried.
    pub(super) fn apply_edits(&mut self, scene: &mut Scene, work: &mut Vec<DeferredWork>) {
        self.raise_what_is_relative();
        if self.edits.carried.is_empty() {
            self.remove_leaving(scene);
        }
        self.place_put(scene, work);
        self.remove_leaving(scene);
        for node in std::mem::take(&mut self.edits.renewed) {
            self.renew(scene, node, work);
        }
        for node in std::mem::take(&mut self.edits.unboxed) {
            if let Some(node) = self.live(node) {
                self.give_box(scene, node);
            }
        }
        for (node, line) in std::mem::take(&mut self.edits.lined) {
            if let Some(node) = self.live(node) {
                self.give_line(scene, node, line);
            }
        }
        for node in std::mem::take(&mut self.edits.posed) {
            self.pose_late(scene, node);
        }
        for node in std::mem::take(&mut self.edits.floated) {
            let node = self.live(node);
            if let Some(node) = node.filter(|node| !self.drafts.is_waiting(*node)) {
                self.float_or_not(scene, node);
            }
        }
        let mut parents = Vec::new();
        if !self.edits.stacked.is_empty() {
            self.note_moved_elements();
        }
        for node in std::mem::take(&mut self.edits.stacked) {
            let node = self.live(node);
            parents.extend(node.and_then(|node| self.parent_to_stack(node)));
        }
        parents.sort_unstable();
        parents.dedup();
        for parent in parents {
            self.stack_children(scene, self.pane_inside(parent), parent);
        }
        work.extend(self.edits.ended.drain(..).map(DeferredWork::Dispose));
    }

    fn raise_what_is_relative(&mut self) {
        let mut parents = std::mem::take(&mut self.edits.reordered);
        parents.sort_unstable_by_key(|parent| parent.node);
        parents.dedup();
        for parent in parents {
            if let Some(parent) = self.live(parent) {
                self.raise_relative_children(parent);
            }
        }
    }

    pub(super) fn scope_by_hand(&mut self, binding: &Binding) -> Option<Scope> {
        if !self.edits.has_nodes {
            return None;
        }
        let of = self.node_of(binding);
        let holder = self.holder_of(of)?;
        Some(if holder == of {
            self.own_scope(of)
        } else {
            self.scope_of(holder)
        })
    }

    fn set_node_layout(
        &mut self,
        target: NodeRef,
        mut style: Style,
        rules: Option<Rc<dyn Arrange>>,
    ) {
        let Some(node) = self.live(target) else {
            return;
        };
        self.set_rules(node, rules);
        if self.is_shown_at_times(node) {
            style.hidden = self.nodes.tree.style(node).hidden;
        }
        let covered = self.nodes.tree.may_cover(node);
        if self.drafts.is_waiting(node) {
            self.nodes.tree.restyle(node, style);
        } else {
            if covered != style.may_cover() {
                self.edits.floated.push(target);
            }
            self.set_layout_style(node, style);
        }
        self.reorder_around(node);
        if let Some(parent) = self.nodes.tree.parent(node).filter(|_| covered) {
            self.raise_later(parent);
        }
    }

    // A margin that follows a signal pulls an element over its neighbors from some moment on.
    pub(super) fn follow_layout(&mut self, node: usize, style: Style) {
        let has_turned = style.may_cover() != self.nodes.tree.may_cover(node);
        self.set_layout_style(node, style);
        if has_turned {
            self.edits.floated.push(self.node_ref(node));
            if let Some(parent) = self.nodes.tree.parent(node) {
                self.raise_later(parent);
            }
        }
    }

    fn element_with_layout_of(&self, target: NodeRef) -> Option<Element> {
        let node = self.live(target)?;
        let mut element = blank();
        element.layout = self.nodes.tree.style(node);
        Some(match self.nodes.tree.rules(node) {
            Some(rules) => element.arrange(rules.clone()),
            None => element,
        })
    }
}

pub(crate) fn add(mut element: Element) -> NodeRef {
    let field = element.extract_field();
    let node = with(|host| {
        let mut node = host.add_draft(&mut element, field);
        if element.is_over_app {
            node = host.hold_place_of(node);
        }
        host.drafts.hold_by_hand(node);
        host.edits.has_nodes = true;
        host.node_ref(node)
    });
    element.keep_spare();
    node
}

fn with_shown<R>(node: NodeRef, act: impl FnOnce(&mut Host, NodeRef) -> R) -> R {
    with(|host| {
        let shown = host.shown_by(node);
        act(host, shown)
    })
}

pub(crate) fn mold(element: Element) -> Result<Mold, &'static str> {
    let node = add(element);
    let mold = read(|host| host.mold(node));
    take_out(node);
    mold
}

pub(crate) fn copy(mold: &mut Mold) -> NodeRef {
    with(|host| host.copy(mold))
}

pub(crate) fn describe(node: NodeRef, element: Element) {
    let mut element = filling_if_root(node, element);
    let field = element.extract_field();
    let ended = with_shown(node, |host, node| host.describe(node, &mut element, field));
    if let Some(ended) = ended {
        ended.dispose();
    }
}

pub(crate) fn build(describe: impl FnOnce() -> Element) -> NodeRef {
    let make = || scope(|| add(describe()));
    let (scope, node) = match read(|host| host.edits.app) {
        Some(app) => app.run(make),
        None => unowned(make),
    };
    with(|host| host.edits.scopes.insert(node.node, scope));
    node
}

pub(crate) fn put(parent: NodeRef, child: NodeRef, next: Option<NodeRef>) {
    with(|host| host.put(parent, child, next));
}

pub(crate) fn take_out(node: NodeRef) {
    with(|host| host.take_out(node));
}

pub(crate) fn mask(node: NodeRef, mask: Option<NodeRef>) {
    with_shown(node, |host, node| host.mask(node, mask));
}

#[inline]
pub(crate) fn fill(node: NodeRef, color: Prop<Rgba>) {
    paint_part(node, Painted::Fill, color, Host::fill);
}

#[inline]
pub(crate) fn border(node: NodeRef, width: Prop<f32>, color: Prop<Rgba>) {
    let line = both(width, color);
    paint_part(node, Painted::Border, line, |host, node, (width, color)| {
        host.border(node, width, color);
    });
}

fn both<A: Clone + 'static, B: Clone + 'static>(one: Prop<A>, other: Prop<B>) -> Prop<(A, B)> {
    match (one, other) {
        (Prop::Fixed(one), Prop::Fixed(other)) => Prop::Fixed((one, other)),
        (one, other) => {
            let (one, other) = (one.reader(), other.reader());
            Prop::Reactive(Box::new(move || (one(), other())))
        }
    }
}

#[inline]
pub(crate) fn radius(node: NodeRef, radius: Prop<f32>) {
    paint_part(node, Painted::Radius, radius, |host, node, radius| {
        host.round(node, |radii| radii.radius(radius));
    });
}

pub(crate) fn round(node: NodeRef, change: impl Fn(Radii) -> Radii) {
    with_shown(node, |host, node| {
        if let Some(node) = host.live(node) {
            host.round(node, change);
        }
    });
}

pub(crate) fn tint(node: NodeRef, color: Option<Rgba>) {
    with_shown(node, |host, node| host.tint(node, color));
}

pub(crate) fn write(node: NodeRef, content: String) {
    let parts = with(|host| {
        let node = host.live(node)?;
        let waiting = host.drafts.take_parts(node);
        host.set_text(node, content);
        waiting
    });
    drop(parts);
}

#[inline]
pub(crate) fn ink(node: NodeRef, color: Prop<Rgba>) {
    paint_part(node, Painted::Ink, color, Host::set_text_color);
}

pub(crate) fn with_layout_of(node: NodeRef) -> Option<Element> {
    with_shown(node, |host, node| host.element_with_layout_of(node))
}

fn filling_if_root(node: NodeRef, element: Element) -> Element {
    if node.node == ROOT {
        element.filling_window()
    } else {
        element
    }
}

pub(crate) fn set_layout(node: NodeRef, from: Element) {
    let mut from = filling_if_root(node, from);
    let rules = from.take_rules();
    with_shown(node, |host, node| {
        host.set_node_layout(node, from.layout, rules);
    });
}

#[inline]
pub(crate) fn offset(node: NodeRef, by: Prop<[f32; 2]>) {
    following::pose(node, by, Pose::Offset, Motion::Offset);
}

#[inline]
pub(crate) fn opacity(node: NodeRef, opacity: Prop<f32>) {
    following::pose(node, opacity, Pose::Opacity, Motion::Opacity);
}

#[inline]
pub(crate) fn scale(node: NodeRef, by: Prop<f32>) {
    following::pose(node, by, |by| Pose::Scale([by, by]), Motion::Scale);
}

#[inline]
pub(crate) fn scale_axes(node: NodeRef, by: Prop<[f32; 2]>) {
    following::pose(node, by, Pose::Scale, Motion::ScaleAxes);
}

#[inline]
pub(crate) fn rotation(node: NodeRef, radians: Prop<f32>) {
    following::pose(node, radians, Pose::Rotation, Motion::Rotation);
}

pub(crate) fn frame_at_once(node: NodeRef) -> Option<Rect> {
    pose_as_shown();
    for (scope, bindings) in with(Host::take_sizes) {
        scope.run(|| bind(bindings));
    }
    with_shown(node, Host::frame_at_once)
}

pub(crate) fn scrolls_at_once(node: NodeRef) -> [bool; 2] {
    with_shown(node, Host::scrolls_at_once).unwrap_or_default()
}

pub(crate) fn is_alive(node: NodeRef) -> bool {
    read(|host| host.is_alive(node))
}
