//! The parts of a text that are tapped.

use std::ops::Range;

use aratu_scene::Rect;

use super::bindings::Binding;
use super::gestures::listeners::Tap;
use super::nodes::NodeRef;
use super::{Host, with};
use crate::element::props::Prop;
use crate::rich::Span;

/// How far from the words of a link, in points, a finger still taps it.
const NEAR: f32 = 4.0;

/// The bytes of a text that a link has, and what a tap on them runs.
pub(crate) struct Link {
    range: Range<usize>,
    tap: Option<Tap>,
}

/// One of the links of a text, by number.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinkRef {
    pub(super) text: NodeRef,
    pub(super) number: usize,
}

/// Bits of an element's identity that its slot takes, under those of the number of a link in it.
const SLOT: u32 = 24;

impl LinkRef {
    /// The identity of the link for assistive technologies: that of its text, and its number.
    pub(super) fn id(self) -> u64 {
        self.text.id() | (self.number as u64 + 1).min(0xff) << SLOT
    }

    /// The text an identity is of, and the link in it if it is one's.
    pub(super) fn from_id(id: u64) -> (NodeRef, Option<Self>) {
        let number = (id >> SLOT & 0xff) as usize;
        let text = NodeRef::from_id(id & !(0xff << SLOT));
        let link = number.checked_sub(1).map(|number| Self { text, number });
        (text, link)
    }
}

impl Host {
    /// Puts spans in the place of what a text shows, now or whenever what they read changes.
    pub(super) fn show_spans(
        &mut self,
        node: usize,
        spans: Prop<Vec<Span>>,
        bindings: &mut Vec<Binding>,
    ) {
        match spans {
            Prop::Fixed(spans) => self.set_spans(node, spans),
            Prop::Reactive(spans) => bindings.push(Binding::Spans(node, spans)),
        }
    }

    pub(super) fn set_spans(&mut self, node: usize, spans: Vec<Span>) {
        let label = self.labels.of_node[node].and_then(|label| self.labels.all[label].as_mut());
        let (Some(label), Some(text)) = (label, self.labels.system.as_mut()) else {
            return;
        };
        let (mut content, mut looks) = (String::new(), Vec::with_capacity(spans.len()));
        let mut links = Vec::new();
        for span in spans {
            let start = content.len();
            content.push_str(&span.words);
            looks.push((content.len(), span.look));
            if let Some(tap) = span.tap {
                links.push(Link {
                    range: start..content.len(),
                    tap: Some(tap),
                });
            }
        }
        let style = label.paragraph.style();
        text.set_spans(&mut label.paragraph, &content, looks, style);
        label.content = content;
        self.nodes.noted[node] |= !links.is_empty();
        match links.is_empty() {
            true => self.listeners.links.remove(&node),
            false => self.listeners.links.insert(node, links),
        };
        self.due.layout = true;
        self.nodes.tree.mark_dirty(node);
        self.touch(node);
    }

    /// The boxes of a link in what its text is in, one for each row.
    fn boxes_of(&self, link: LinkRef) -> Option<Vec<Rect>> {
        let node = link.text.node;
        let range = &self.listeners.links.get(&node)?.get(link.number)?.range;
        let label = self.labels.all[self.labels.of_node[node]?].as_ref()?;
        let [left, top] = label.origin;
        let mut boxes = Vec::new();
        (label.paragraph).highlight(&label.content, range.clone(), |rect| {
            boxes.push(rect.at(left + rect.x, top + rect.y));
        });
        Some(boxes)
    }

    /// The links of a text, with a box around each and its words.
    pub(super) fn links_in(&self, node: usize) -> impl Iterator<Item = (LinkRef, Rect, &str)> {
        let text = self.node_ref(node);
        let count = self.listeners.links.get(&node).map_or(0, Vec::len);
        (0..count).filter_map(move |number| {
            let link = LinkRef { text, number };
            let boxes = self.boxes_of(link)?.into_iter();
            let around = boxes.reduce(|one, other| {
                let (x, y) = (one.x.min(other.x), one.y.min(other.y));
                let right = (one.x + one.w).max(other.x + other.w);
                let bottom = (one.y + one.h).max(other.y + other.h);
                Rect::new(x, y, right - x, bottom - y)
            })?;
            let label = self.labels.all[self.labels.of_node[node]?].as_ref()?;
            let range = self.listeners.links.get(&node)?[number].range.clone();
            Some((link, around, &label.content[range]))
        })
    }

    /// The link of a text that a point of the window is on, or the nearest one it is by.
    pub(super) fn link_at(&self, node: usize, at: [f32; 2]) -> Option<LinkRef> {
        let links = self.listeners.links.get(&node)?;
        let [x, y] = self.content_at(self.space_of(node), at)?;
        let text = self.node_ref(node);
        let away = |link: LinkRef| {
            let of = |rect: Rect| {
                let across = (rect.x - x).max(x - rect.x - rect.w).max(0.0);
                across.max(rect.y - y).max(y - rect.y - rect.h)
            };
            let boxes = self.boxes_of(link)?.into_iter().map(of);
            boxes.reduce(f32::min).filter(|away| *away <= NEAR)
        };
        let links = (0..links.len()).map(|number| LinkRef { text, number });
        let near = links.filter_map(|link| Some((link, away(link)?)));
        let nearest = near.min_by(|(_, one), (_, other)| one.total_cmp(other));
        nearest.map(|(link, _)| link)
    }

    fn link_mut(&mut self, link: LinkRef) -> Option<&mut Link> {
        let held = self.holds(link.text);
        let links = self
            .listeners
            .links
            .get_mut(&link.text.node)
            .filter(|_| held)?;
        links.get_mut(link.number)
    }
}

/// Runs what a tap on a link does, outside the host, which it may come back into.
pub(crate) fn tap_link(link: LinkRef) {
    let tap = with(|host| host.link_mut(link)?.tap.take());
    let Some(mut tap) = tap else { return };
    tap();
    with(|host| {
        if let Some(link) = host.link_mut(link)
            && link.tap.is_none()
        {
            link.tap = Some(tap);
        }
    });
}
