//! Elements that are put, changed and taken out by hand, through a `Node`. The tree changes at once,
//! and the scene with the next flush.

mod looks;
pub(super) mod poses;

use aratu_layout::Style;
use aratu_reactive::{Scope, scope, unowned};
use aratu_scene::{QuadStyle, Rect, Rgba, Scene};
use rustc_hash::FxHashMap;

use super::bindings::{Binding, Pose};
use super::dynamic::DeferredWork;
use super::nodes::{NodeRef, ROOT};
use super::{Host, with};
use crate::element::Element;
use poses::Stance;

#[derive(Default)]
pub(super) struct Edits {
    pub(super) app: Option<Scope>,
    arriving: Vec<NodeRef>,
    leaving: Vec<NodeRef>,
    unboxed: Vec<NodeRef>,
    posed: Vec<NodeRef>,
    stances: FxHashMap<usize, Stance>,
    floated: Vec<NodeRef>,
    carried: Vec<NodeRef>,
    stacked: Vec<NodeRef>,
    pub(super) scopes: FxHashMap<usize, Scope>,
    ended: Vec<Scope>,
}

impl Edits {
    pub(super) fn are_pending(&self) -> bool {
        let changed = [&self.unboxed, &self.posed, &self.floated];
        let placed = [&self.arriving, &self.leaving, &self.carried, &self.stacked];
        let mut nodes = changed.iter().chain(&placed);
        nodes.any(|nodes| !nodes.is_empty()) || !self.ended.is_empty()
    }

    pub(super) fn forget(&mut self, node: usize) {
        self.ended.extend(self.scopes.remove(&node));
        self.stances.remove(&node);
    }
}

impl Host {
    fn live(&self, target: NodeRef) -> Option<usize> {
        self.is_alive(target).then_some(target.node)
    }

    fn put(&mut self, parent: NodeRef, child: NodeRef, next: Option<NodeRef>) {
        let (Some(parent), Some(node)) = (self.live(parent), self.live(child)) else {
            return;
        };
        let next = next.and_then(|next| self.live(next));
        self.expect_a_place(parent, node, next);
        let was_in = self.nodes.tree.parent(node);
        self.nodes.tree.detach(node);
        match next {
            Some(next) => self.nodes.tree.insert_before(next, node),
            None => self.nodes.tree.append(parent, node),
        }
        if self.drafts.is_waiting(node) {
            if self.drafts.is_waiting(parent) {
                return;
            }
            self.edits.arriving.push(child);
        } else {
            if was_in != Some(parent) {
                self.edits.carried.push(child);
                let floats = self.floats_by_hand(node);
                (self.edits.floated).extend((self.floats.holds(node) != floats).then_some(child));
            }
            self.edits.stacked.push(child);
        }
        self.touch(node);
        self.touch(parent);
        if let Some(before) = was_in.filter(|before| *before != parent) {
            self.touch(before);
        }
        self.pending.layout = true;
    }

    fn expect_a_place(&self, parent: usize, node: usize, next: Option<usize>) {
        assert!(
            self.labels.of_node[parent].is_none(),
            "a text has no children: put both in a row or a column"
        );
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
            parent != node && !(has_children && self.ancestors(Some(parent)).any(|at| at == node)),
            "an element does not go inside itself"
        );
    }

    fn has_children_of_its_own(&self, node: usize) -> bool {
        if self.drafts.is_waiting(node) {
            return self.drafts.has_children_of_its_own(node);
        }
        let has_rows = |pane: usize| self.panes[pane].rows.is_some();
        self.panes.of_node[node].is_some_and(has_rows) || self.hides_when_empty(node)
    }

    fn hides_when_empty(&self, node: usize) -> bool {
        if self.drafts.is_waiting(node) {
            return self.drafts.hides_when_empty(node);
        }
        self.panes.of_node[node].is_some_and(|pane| {
            let pane = &self.panes[pane];
            pane.region.is_some() || pane.keyed.is_some()
        })
    }

    fn take_out(&mut self, target: NodeRef) {
        let Some(node) = self.live(target) else {
            return;
        };
        assert!(node != ROOT, "the root of the app stays");
        let parent = self.nodes.tree.parent(node);
        self.nodes.tree.detach(node);
        if self.drafts.is_waiting(node) {
            self.take_out_shown_in(node);
            self.free_linked_drafts(node);
        } else {
            self.edits.leaving.push(target);
        }
        if let Some(parent) = parent.filter(|parent| !self.drafts.is_waiting(*parent)) {
            self.touch(parent);
            self.pending.layout = true;
        }
    }

    // What is on the screen may be in what is not there yet.
    fn take_out_shown_in(&mut self, draft: usize) {
        for at in 0..self.edits.carried.len() {
            let target = self.edits.carried[at];
            let shown = self.live(target);
            let is_inside = |node: &usize| self.ancestors(Some(*node)).any(|at| at == draft);
            if let Some(node) = shown.filter(is_inside) {
                self.nodes.tree.detach(node);
                self.edits.leaving.push(target);
            }
        }
    }

    fn remove_leaving(&mut self, scene: &mut Scene) {
        for node in std::mem::take(&mut self.edits.leaving) {
            if let Some(node) = self.live(node) {
                self.remove(scene, node);
            }
        }
    }

    pub(super) fn is_attached(&self, node: usize) -> bool {
        let last = self.ancestors(Some(node)).last();
        last == Some(ROOT) || last == self.overlays.root_node()
    }

    fn expect_to_leave(&self, target: NodeRef) -> bool {
        let outermost = self.ancestors(Some(target.node)).last();
        let is_never_shown = outermost.is_some_and(|node| self.drafts.is_waiting(node));
        assert!(
            !is_never_shown || self.drafts.is_waiting(target.node),
            "an element on the screen went into one that is not: put what it went into there too"
        );
        false
    }

    // What came or moved, each after those that it is in, so that it goes where they are for good.
    fn place_put(&mut self, scene: &mut Scene, work: &mut Vec<DeferredWork>) {
        let mut placed = std::mem::take(&mut self.edits.arriving);
        if !self.edits.carried.is_empty() {
            placed.append(&mut self.edits.carried);
            placed.retain(|it| self.is_attached(it.node) || self.expect_to_leave(*it));
            placed.sort_by_cached_key(|it| self.ancestors(Some(it.node)).count());
        }
        for target in placed {
            let node = self.live(target);
            let place = node.and_then(|node| Some((node, self.nodes.tree.parent(node)?)));
            let Some((node, parent)) = place else {
                continue;
            };
            if self.drafts.is_waiting(node) {
                self.show_arrived(scene, node, parent, work);
                continue;
            }
            self.make_room_in_float(scene, parent);
            self.moves_in_float(parent);
            self.carry(scene, node, self.pane_inside(parent));
        }
    }

    // What moved out of an element that leaves is painted there until it is carried.
    pub(super) fn apply_edits(&mut self, scene: &mut Scene, work: &mut Vec<DeferredWork>) {
        if self.edits.carried.is_empty() {
            self.remove_leaving(scene);
        }
        self.place_put(scene, work);
        self.remove_leaving(scene);
        for node in std::mem::take(&mut self.edits.unboxed) {
            if let Some(node) = self.live(node) {
                self.give_box(scene, node);
            }
        }
        for node in std::mem::take(&mut self.edits.posed) {
            self.pose_late(scene, node);
        }
        for node in std::mem::take(&mut self.edits.floated) {
            if let Some(node) = self.live(node) {
                self.float_or_not(scene, node);
            }
        }
        let mut parents = Vec::new();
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

    fn parent_to_stack(&mut self, node: usize) -> Option<usize> {
        let parent = self.nodes.tree.parent(node)?;
        if let Some(overlay) = self.overlay_around(self.pane_inside(parent)) {
            self.floats.note_change_in(overlay);
        }
        let is_apart = self.panes.moved[node].is_some() && !self.floats.holds(node);
        let is_last = self.nodes.tree.next_sibling(node).is_none();
        (is_apart && !is_last).then_some(parent)
    }

    fn show_arrived(
        &mut self,
        scene: &mut Scene,
        node: usize,
        parent: usize,
        work: &mut Vec<DeferredWork>,
    ) {
        if self.drafts.is_waiting(parent) {
            return;
        }
        if !self.floats.is_empty() {
            let inside = self.draft_content(node);
            if inside.has_layers {
                self.make_room_in_float(scene, parent);
            }
            if inside.moves {
                self.moves_in_float(parent);
            }
            self.paint_in_float(parent, inside.paints);
        }
        let pane = self.pane_inside(parent);
        let bindings = self.mount_draft(scene, pane, node, None);
        self.touch(node);
        self.touch(parent);
        self.edits.stacked.push(self.node_ref(node));
        let mut by_scope: Vec<(usize, Scope, Vec<Binding>)> = Vec::new();
        for binding in bindings {
            let holder = self.holder_of(self.node_of(&binding)).unwrap_or(node);
            match by_scope.last_mut().filter(|(last, ..)| *last == holder) {
                Some((.., bindings)) => bindings.push(binding),
                None => by_scope.push((holder, self.scope_of(holder), vec![binding])),
            }
        }
        let bind = |(_, scope, bindings)| DeferredWork::Bind(scope, bindings);
        work.extend(by_scope.into_iter().map(bind));
    }

    fn holder_of(&self, node: usize) -> Option<usize> {
        let mut around = self.ancestors(Some(node));
        around.find(|node| self.drafts.is_by_hand(*node))
    }

    fn node_of(&self, binding: &Binding) -> usize {
        match binding {
            Binding::Layout(node, _)
            | Binding::Fill(node, _)
            | Binding::Ink(node, _)
            | Binding::Text(node, _)
            | Binding::Icon(node, _)
            | Binding::Spans(node, _)
            | Binding::Image(node, _)
            | Binding::Field(node, _)
            | Binding::FieldInk(node, _)
            | Binding::Border(node, _)
            | Binding::Edge(node, ..)
            | Binding::Gradient(node, _)
            | Binding::Shadow(node, _)
            | Binding::Focus(node, _)
            | Binding::SharedKey(node, _) => *node,
            Binding::Rows(pane, ..)
            | Binding::Position(pane, _)
            | Binding::Shown(pane, _)
            | Binding::Each(pane, _)
            | Binding::Motions(pane, _) => self.content_node(*pane),
        }
    }

    fn scope_of(&mut self, holder: usize) -> Scope {
        let app = self.edits.app;
        *self.edits.scopes.entry(holder).or_insert_with(|| {
            let make = || scope(|| ()).0;
            app.map_or_else(|| unowned(make), |app| app.run(make))
        })
    }

    // What `show`, `each` and the lists inside of an element make goes away with it.
    pub(super) fn owner_by_hand(&mut self, node: usize) -> Option<Scope> {
        let holder = self.holder_of(node)?;
        Some(self.scope_of(holder))
    }

    fn set_node_layout(&mut self, target: NodeRef, mut style: Style) {
        let Some(node) = self.live(target) else {
            return;
        };
        if self.hides_when_empty(node) {
            style.hidden = self.nodes.tree.style(node).hidden;
        }
        if self.drafts.is_waiting(node) {
            return self.nodes.tree.restyle(node, style);
        }
        if self.nodes.tree.style(node).absolute != style.absolute {
            self.edits.floated.push(target);
        }
        self.set_layout_style(node, style);
    }

    fn node_layout(&self, target: NodeRef) -> Option<Style> {
        self.live(target).map(|node| *self.nodes.tree.style(node))
    }
}

pub(crate) fn add(mut element: Element) -> NodeRef {
    let field = element.extract_field();
    with(|host| {
        let node = host.add_draft(&mut element, field);
        host.drafts.hold_by_hand(node);
        host.node_ref(node)
    })
}

pub(crate) fn build(describe: impl FnOnce() -> Element) -> NodeRef {
    let make = || scope(|| add(describe()));
    let (scope, node) = match with(|host| host.edits.app) {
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

pub(crate) fn paint(node: NodeRef, change: impl FnOnce(QuadStyle) -> QuadStyle) {
    with(|host| host.paint(node, change));
}

pub(crate) fn write(node: NodeRef, content: String) {
    with(|host| {
        if let Some(node) = host.live(node) {
            host.set_text(node, content);
        }
    });
}

pub(crate) fn ink(node: NodeRef, color: Rgba) {
    with(|host| {
        if let Some(node) = host.live(node) {
            host.set_text_color(node, color);
        }
    });
}

pub(crate) fn layout(node: NodeRef) -> Option<Style> {
    with(|host| host.node_layout(node))
}

pub(crate) fn set_layout(node: NodeRef, layout: Style) {
    with(|host| host.set_node_layout(node, layout));
}

pub(crate) fn offset(node: NodeRef, by: [f32; 2]) {
    with(|host| host.pose_by_hand(node, Pose::Offset(by)));
}

pub(crate) fn opacity(node: NodeRef, opacity: f32) {
    with(|host| host.pose_by_hand(node, Pose::Opacity(opacity)));
}

pub(crate) fn scale(node: NodeRef, by: f32) {
    with(|host| host.pose_by_hand(node, Pose::Scale(by)));
}

pub(crate) fn rotation(node: NodeRef, radians: f32) {
    with(|host| host.pose_by_hand(node, Pose::Rotation(radians)));
}

pub(crate) fn frame_at_once(node: NodeRef) -> Option<Rect> {
    with(|host| host.frame_at_once(node))
}

pub(crate) fn is_alive(node: NodeRef) -> bool {
    with(|host| host.is_alive(node))
}
