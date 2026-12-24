//! Elements that are put, changed and taken out by hand, through a `Node`. The tree changes at once,
//! and the scene with the next flush.

use aratu_layout::Style;
use aratu_reactive::{Scope, scope, unowned};
use aratu_scene::{LayerId, QuadStyle, Rect, Rgba, Scene};
use rustc_hash::FxHashMap;

use super::bindings::Binding;
use super::dynamic::DeferredWork;
use super::nodes::{NodeRef, ROOT};
use super::{Host, with};
use crate::element::Element;

#[derive(Default)]
pub(super) struct Edits {
    pub(super) app: Option<Scope>,
    arriving: Vec<NodeRef>,
    leaving: Vec<usize>,
    unboxed: Vec<NodeRef>,
    stacked: Vec<NodeRef>,
    pub(super) scopes: FxHashMap<usize, Scope>,
    ended: Vec<Scope>,
}

impl Edits {
    pub(super) fn are_pending(&self) -> bool {
        let nodes = [&self.arriving, &self.unboxed, &self.stacked];
        nodes.iter().any(|nodes| !nodes.is_empty())
            || !self.leaving.is_empty()
            || !self.ended.is_empty()
    }

    pub(super) fn forget(&mut self, node: usize) {
        self.ended.extend(self.scopes.remove(&node));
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
        if self.drafts.is_waiting(parent) {
            return;
        }
        if self.drafts.is_waiting(node) {
            self.edits.arriving.push(child);
        } else if self.panes.moved[node].is_some() {
            self.edits.stacked.push(self.node_ref(parent));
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
        let is_shown = !self.drafts.is_waiting(node);
        assert!(
            !(is_shown && self.drafts.is_waiting(parent)),
            "an element on the screen goes into another that is there"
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
        self.panes.of_node[node].is_some_and(|pane| {
            let pane = &self.panes[pane];
            pane.rows.is_some() || pane.region.is_some() || pane.keyed.is_some()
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
            self.free_linked_drafts(node);
        } else {
            self.edits.leaving.push(node);
        }
        if let Some(parent) = parent.filter(|parent| !self.drafts.is_waiting(*parent)) {
            self.touch(parent);
            self.pending.layout = true;
        }
    }

    pub(super) fn apply_edits(&mut self, scene: &mut Scene, work: &mut Vec<DeferredWork>) {
        for node in std::mem::take(&mut self.edits.leaving) {
            self.remove(scene, node);
        }
        for node in std::mem::take(&mut self.edits.arriving) {
            self.show_arrived(scene, node, work);
        }
        for node in std::mem::take(&mut self.edits.unboxed) {
            if let Some(node) = self.live(node) {
                self.give_box(scene, node);
            }
        }
        for parent in std::mem::take(&mut self.edits.stacked) {
            if let Some(parent) = self.live(parent) {
                let pane = self.pane_inside(parent);
                self.stack_children(scene, pane, parent);
            }
        }
        work.extend(self.edits.ended.drain(..).map(DeferredWork::Dispose));
    }

    fn pane_inside(&self, node: usize) -> usize {
        self.panes.of_node[node].unwrap_or_else(|| self.pane_of(node))
    }

    fn show_arrived(&mut self, scene: &mut Scene, node: NodeRef, work: &mut Vec<DeferredWork>) {
        let node = self.live(node).filter(|node| self.drafts.is_waiting(*node));
        let place = node.and_then(|node| Some((node, self.nodes.tree.parent(node)?)));
        let Some((node, parent)) = place.filter(|(_, parent)| !self.drafts.is_waiting(*parent))
        else {
            return;
        };
        let pane = self.pane_inside(parent);
        let bindings = self.mount_draft(scene, pane, node, None);
        self.touch(node);
        self.touch(parent);
        if self.panes.moved[node].is_some() && self.nodes.tree.next_sibling(node).is_some() {
            self.edits.stacked.push(self.node_ref(parent));
        }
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

    fn paint(&mut self, target: NodeRef, change: impl FnOnce(QuadStyle) -> QuadStyle) {
        let Some(node) = self.live(target) else {
            return;
        };
        let before = self.boxes.styles[node];
        let style = change(before);
        self.boxes.styles[node] = style;
        let is_seen = style.fill.0[3] > 0 || style.border_width() > 0.0;
        if self.drafts.is_waiting(node) {
            return self.drafts.give_box(node, is_seen);
        }
        if style == before {
            return;
        }
        if self.boxes.quads[node].is_some() {
            self.boxes.changed_styles.push(node);
        } else if is_seen {
            self.edits.unboxed.push(target);
        }
        if self.pictures.of_node[node].is_some() {
            self.pictures.changed.push(node);
        }
        if self.nodes.noted[node] {
            self.boxes.changed_decorations.push(node);
        }
    }

    fn layer_around(&self, node: usize, pane: usize) -> Option<LayerId> {
        let outer = self.nodes.tree.parent(node);
        let around = self.ancestors(outer.filter(|_| self.panes.moved[node].is_none()));
        let mut around = around.take_while(|around| self.pane_of(*around) == pane);
        around.find_map(|around| Some(self.boxes.quads[around]?.0))
    }

    fn give_box(&mut self, scene: &mut Scene, node: usize) {
        if self.boxes.quads[node].is_some() {
            return;
        }
        let pane = self.pane_of(node);
        let layer = match self.layer_around(node, pane) {
            Some(layer) => layer,
            None => self.first_layer(scene, pane),
        };
        self.panes.painted[layer.index()] += 1;
        self.add_box_in(scene, layer, node);
        self.raise_inside(scene, node, layer);
        self.fields_changed();
        self.touch(node);
        self.pending.layout = true;
    }

    fn raise_inside(&mut self, scene: &mut Scene, root: usize, layer: LayerId) {
        let mut pending: Vec<usize> = self.nodes.tree.children(root).collect();
        while let Some(node) = pending.pop() {
            if self.panes.moved[node].is_some() {
                continue;
            }
            let around = self.quad_around(node, layer);
            let lowest = self.lowest_quad(node, layer);
            if lowest.zip(around).is_some_and(|(own, around)| own < around) {
                self.move_box(scene, node, layer);
            }
            if self.panes.of_node[node].is_none() {
                pending.extend(self.nodes.tree.children(node));
            }
        }
    }

    fn set_node_layout(&mut self, target: NodeRef, style: Style) {
        match self.live(target) {
            Some(node) if self.drafts.is_waiting(node) => self.nodes.tree.restyle(node, style),
            Some(node) => self.set_layout_style(node, style),
            None => {}
        }
    }

    fn frame_at_once(&mut self, target: NodeRef) -> Option<Rect> {
        let node = self.live(target).filter(|_| self.view.2 > 0.0)?;
        if self.pending.layout {
            self.settle_layout();
            self.pending.layout = true;
        }
        let [_, _, w, h] = self.nodes.tree.rect(node);
        let (mut x, mut y, mut last) = (0.0, 0.0, node);
        for at in self.ancestors(Some(node)) {
            let [left, top, ..] = self.nodes.tree.rect(at);
            (x, y, last) = (x + left, y + top + self.nodes.lifts[at], at);
        }
        let is_there = last == ROOT || Some(last) == self.overlays.root_node();
        is_there.then(|| self.to_window_rect(self.pane_of(node), Rect::new(x, y, w, h)))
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
    with(|host| Some(*host.nodes.tree.style(host.live(node)?)))
}

pub(crate) fn set_layout(node: NodeRef, style: Style) {
    with(|host| host.set_node_layout(node, style));
}

pub(crate) fn frame_at_once(node: NodeRef) -> Option<Rect> {
    with(|host| host.frame_at_once(node))
}

pub(crate) fn is_alive(node: NodeRef) -> bool {
    with(|host| host.is_alive(node))
}
