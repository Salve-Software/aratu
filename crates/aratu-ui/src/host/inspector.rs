//! What is at a point of the screen, for the inspector of an app in development.

use std::panic::Location;

use aratu_layout::Axis;
use aratu_scene::Rect;

use super::access::AccessContext;
use super::panes::Pane;
use super::{Host, read};

/// An element on the screen, as the inspector shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Inspected {
    pub kind: &'static str,
    pub text: String,
    /// In the window.
    pub frame: Rect,
    /// At the left, the top, the right and the bottom.
    pub padding: [f32; 4],
    pub gap: f32,
    pub font_size: Option<f32>,
    pub source: Option<&'static Location<'static>>,
}

/// Returns the elements at a point of the window, each inside of the one before.
pub fn inspect(x: f32, y: f32) -> Vec<Inspected> {
    read(|host| {
        let mut path = Vec::new();
        let over_app = host.overlays.root().map(|root| (root.node, root.pane));
        for (node, pane) in over_app.into_iter().chain([(0, 0)]) {
            let context = host.context_in(pane, AccessContext::SCREEN);
            let has_nodes = host.nodes.count > 0;
            let found = has_nodes && host.find_path(node, [x, y], context, &mut path);
            if found && (node == 0 || path.len() > 1) {
                break;
            }
            path.clear();
        }
        path
    })
}

impl Host {
    fn find_path(
        &self,
        node: usize,
        at: [f32; 2],
        mut context: AccessContext,
        path: &mut Vec<Inspected>,
    ) -> bool {
        if self.nodes.sources[node].is_tool || self.masks.holds(node) {
            return false;
        }
        if let Some(pane) = self.panes.moved.get(node) {
            if self.panes[pane].place.opacity <= 0.0 {
                return false;
            }
            context = self.context_in(pane, context);
        }
        let depth = path.len();
        path.push(self.inspected(node, context));
        let visible = context.visible_part(self.frame_from_start(node));
        let inside = self.panes.of_node.get(node);
        let inside = inside.map_or(context, |pane| self.context_in(pane, context));
        let children: Vec<usize> = self.nodes.tree.children(node).collect();
        let is_found = |child: &usize| self.find_path(*child, at, inside, path);
        if children.iter().rev().any(is_found)
            || visible.is_some_and(|visible| visible.contains(at[0], at[1]))
        {
            return true;
        }
        path.truncate(depth);
        false
    }

    fn inspected(&self, node: usize, context: AccessContext) -> Inspected {
        let style = self.nodes.tree.style(node);
        let label = self
            .labels
            .of_node
            .get(node)
            .and_then(|label| self.labels.all[label].as_ref());
        Inspected {
            kind: self.kind_of(node),
            text: label.map_or_else(String::new, |label| label.paragraph.text().to_owned()),
            frame: context.bounds(self.frame_from_start(node)),
            padding: self.nodes.tree.padding(node),
            gap: self.nodes.tree.gaps(node)[style.direction as usize],
            font_size: label.map(|label| label.paragraph.style().size),
            source: self.nodes.sources[node].place,
        }
    }

    // The rows of a long list are placed from one near sight, and what holds all of them is not.
    fn frame_from_start(&self, node: usize) -> Rect {
        let frame = self.nodes.frames[node];
        let list = self.nodes.tree.parent(node);
        let pane = list.and_then(|list| self.panes.of_node.get(list));
        let pane = pane.map(|pane| &self.panes[pane]);
        let is_spacer = |pane: &&Pane| (pane.rows.as_ref()).is_some_and(|rows| rows.spacer == node);
        let Some(pane) = pane.filter(is_spacer) else {
            return frame;
        };
        let base = pane.way.base as f32;
        match pane.way.axis {
            Axis::Horizontal => frame.at(frame.x - base, frame.y),
            Axis::Vertical => frame.at(frame.x, frame.y - base),
        }
    }

    fn kind_of(&self, node: usize) -> &'static str {
        let pane = self.panes.of_node.get(node).map(|pane| &self.panes[pane]);
        if self.fields.by_node.contains_key(&node) {
            "field"
        } else if self.labels.of_node.get(node).is_some() {
            "text"
        } else if self.pictures.of_node.get(node).is_some() {
            "image"
        } else if self.native_views.number(node).is_some() {
            "native view"
        } else if self.native_views.is_material(node) {
            "material"
        } else if pane.is_some_and(|pane| pane.rows.is_some()) {
            "list"
        } else if pane.is_some_and(|pane| pane.node.is_some() && !pane.only_clips) {
            "scroll"
        } else if self.nodes.tree.style(node).direction == Axis::Horizontal {
            "row"
        } else {
            "column"
        }
    }
}
