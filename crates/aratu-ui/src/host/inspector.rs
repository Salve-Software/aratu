//! What is on the screen, for the inspector of an app in development and for tools that judge a screen.

use std::panic::Location;

use aratu_layout::Axis;
use aratu_scene::Rect;
use aratu_shell::AccessScroll;

use super::access::{AccessContext, scroll_state};
use super::gestures::handlers::GestureHandlers;
use super::gestures::pans::PanAxis;
use super::panes::Pane;
use super::{Host, read};

/// An element on the screen, as the inspector shows it.
#[derive(Clone, Debug, PartialEq)]
pub struct Inspected {
    /// The one of its `Access`, if a screen reader has it.
    pub id: u64,
    /// The place in the list of the element that it is in.
    pub parent: Option<usize>,
    pub kind: &'static str,
    pub text: String,
    /// In the window.
    pub frame: Rect,
    /// The part of the frame that nothing around it cuts off. Another element may be over it.
    pub in_sight: Option<Rect>,
    /// At the left, the top, the right and the bottom.
    pub padding: [f32; 4],
    pub gap: f32,
    pub font_size: Option<f32>,
    /// Where the letters of a text are, which may go past its frame.
    pub letters: Option<Rect>,
    /// How many bytes of a text are shown, if `max_lines` cuts it.
    pub cut_at: Option<usize>,
    pub hears: Vec<Gesture>,
    /// By `accessibility_hidden`, of the element or of what it is in.
    pub is_hidden_from_readers: bool,
    pub scroll: Option<InspectedScroll>,
    pub source: Option<&'static Location<'static>>,
}

/// How far a scroll element is along each axis that it has more on, and whether a finger moves it.
#[derive(Clone, Debug, PartialEq)]
pub struct InspectedScroll {
    pub ways: Vec<AccessScroll>,
    pub is_locked: bool,
}

/// What an element does something for: the name of a method of `Element`, without its `on_`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Gesture {
    Tap,
    DoubleTap,
    LongPress,
    Press,
    PressOutside,
    Pan(PanAxis),
    HeldPan,
    InnerDrag,
    Pinch,
    Touch,
    TouchWithin,
    AccessibilityStep,
}

#[derive(Clone, Copy)]
struct Around {
    context: AccessContext,
    parent: Option<usize>,
    is_hidden: bool,
}

const NOTHING_AROUND: Around = Around {
    context: AccessContext::SCREEN,
    parent: None,
    is_hidden: false,
};

/// Returns the elements at a point of the window, each inside of the one before.
pub fn inspect(x: f32, y: f32) -> Vec<Inspected> {
    read(|host| {
        let mut path = Vec::new();
        for (node, around) in host.roots().into_iter().rev() {
            let found = host.find_path(node, [x, y], around, &mut path);
            if found && (node == 0 || path.len() > 1) {
                break;
            }
            path.clear();
        }
        path
    })
}

/// Returns all elements of the screen, each after the one that it is in and in the order in which they are
/// read, with those that are out of sight or behind others.
pub fn inspect_screen() -> Vec<Inspected> {
    read(|host| {
        let mut found = Vec::new();
        for (node, around) in host.roots() {
            host.inspect_inside(node, around, &mut found);
        }
        found
    })
}

impl GestureHandlers {
    fn heard_by(&self, node: usize) -> Vec<Gesture> {
        let pan = self.pans.get(&node).map(|pan| Gesture::Pan(pan.axis));
        let others = [
            (self.taps.contains_key(&node), Gesture::Tap),
            (self.double_taps.contains_key(&node), Gesture::DoubleTap),
            (self.long_presses.contains_key(&node), Gesture::LongPress),
            (self.presses.contains_key(&node), Gesture::Press),
            (
                self.presses_outside.contains_key(&node),
                Gesture::PressOutside,
            ),
            (self.held_pans.contains_key(&node), Gesture::HeldPan),
            (self.inner_drags.contains_key(&node), Gesture::InnerDrag),
            (self.pinches.contains_key(&node), Gesture::Pinch),
            (self.touches.contains_key(&node), Gesture::Touch),
            (self.listeners.contains_key(&node), Gesture::TouchWithin),
            (self.steps.contains_key(&node), Gesture::AccessibilityStep),
        ];
        let heard = others.into_iter().filter(|(is_heard, _)| *is_heard);
        heard.map(|(_, gesture)| gesture).chain(pan).collect()
    }
}

impl Host {
    fn roots(&self) -> Vec<(usize, Around)> {
        let has_nodes = self.nodes.count > 0;
        let app = has_nodes.then_some((0, 0));
        let over_app = self.overlays.root().map(|root| (root.node, root.pane));
        let roots = app.into_iter().chain(over_app.filter(|_| has_nodes));
        let around = |pane| Around {
            context: self.context_in(pane, AccessContext::SCREEN),
            ..NOTHING_AROUND
        };
        roots.map(|(node, pane)| (node, around(pane))).collect()
    }

    // Of the element itself, unless nobody could see it.
    fn around_element(&self, node: usize, around: Around) -> Option<Around> {
        if self.nodes.sources[node].is_tool() || self.masks.holds(node) {
            return None;
        }
        let moved = self.panes.moved.get(node);
        if moved.is_some_and(|pane| self.panes[pane].place.opacity <= 0.0) {
            return None;
        }
        let spec = self.accessibility.specs.get(&node);
        Some(Around {
            context: moved.map_or(around.context, |pane| self.context_in(pane, around.context)),
            is_hidden: around.is_hidden || spec.is_some_and(|spec| spec.hidden),
            ..around
        })
    }

    fn around_children(&self, node: usize, own: Around, place: usize) -> Around {
        let inside = self.panes.of_node.get(node);
        Around {
            context: inside.map_or(own.context, |pane| self.context_in(pane, own.context)),
            parent: Some(place),
            ..own
        }
    }

    fn find_path(
        &self,
        node: usize,
        at: [f32; 2],
        around: Around,
        path: &mut Vec<Inspected>,
    ) -> bool {
        let Some(own) = self.around_element(node, around) else {
            return false;
        };
        let depth = path.len();
        let element = self.inspected(node, own);
        let is_there = (element.in_sight).is_some_and(|seen| seen.contains(at[0], at[1]));
        path.push(element);
        let inside = self.around_children(node, own, depth);
        let children: Vec<usize> = self.nodes.tree.children(node).collect();
        let is_found = |child: &usize| self.find_path(*child, at, inside, path);
        if children.iter().rev().any(is_found) || is_there {
            return true;
        }
        path.truncate(depth);
        false
    }

    fn inspect_inside(&self, node: usize, around: Around, found: &mut Vec<Inspected>) {
        let Some(own) = self.around_element(node, around) else {
            return;
        };
        let inside = self.around_children(node, own, found.len());
        found.push(self.inspected(node, own));
        let rows = self
            .list_with_rows_in(node)
            .and_then(|list| list.rows.as_ref());
        if let Some(rows) = rows {
            for (_, row) in rows.in_order() {
                self.inspect_inside(row, inside, found);
            }
        } else {
            for child in self.nodes.tree.children(node) {
                self.inspect_inside(child, inside, found);
            }
        }
    }

    fn inspected(&self, node: usize, own: Around) -> Inspected {
        let Around {
            context,
            parent,
            is_hidden,
        } = own;
        let style = self.nodes.tree.style(node);
        let place = self.labels.of_node.get(node);
        let label = place.and_then(|label| self.labels.all[label].as_ref());
        let bounds = place.map(|label| self.labels.spots[label].bounds);
        let frame = self.frame_from_start(node);
        Inspected {
            id: self.node_ref(node).id(),
            parent,
            kind: self.kind_of(node),
            text: label.map_or_else(String::new, |label| label.paragraph.text().to_owned()),
            frame: context.bounds(frame),
            in_sight: context.visible_part(frame),
            padding: self.nodes.tree.padding(node),
            gap: self.nodes.tree.gaps(node)[style.direction as usize],
            font_size: label.map(|label| label.paragraph.style().size),
            letters: bounds.map(|bounds| context.bounds(bounds)),
            cut_at: label.and_then(|label| label.paragraph.cut_at()),
            hears: self.handlers.heard_by(node),
            is_hidden_from_readers: is_hidden,
            scroll: self.scroll_of(node),
            source: self.nodes.sources[node].place(),
        }
    }

    fn scroll_of(&self, node: usize) -> Option<InspectedScroll> {
        let pane = &self.panes[self.panes.of_node.get(node)?];
        let scrolls = pane.node.is_some() && !pane.only_clips;
        scrolls.then(|| InspectedScroll {
            ways: pane
                .ways()
                .filter_map(|way| scroll_state(pane, way))
                .collect(),
            is_locked: pane.is_locked,
        })
    }

    fn list_with_rows_in(&self, node: usize) -> Option<&Pane> {
        let list = self.nodes.tree.parent(node)?;
        let pane = &self.panes[self.panes.of_node.get(list)?];
        let rows = pane.rows.as_ref()?;
        (rows.spacer == node).then_some(pane)
    }

    // The rows of a long list are placed from one near sight, and what holds all of them is not.
    fn frame_from_start(&self, node: usize) -> Rect {
        let frame = self.nodes.frames[node];
        let Some(list) = self.list_with_rows_in(node) else {
            return frame;
        };
        let base = list.way.base as f32;
        match list.way.axis {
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
