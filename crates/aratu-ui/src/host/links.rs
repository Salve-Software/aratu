//! Links inside a text.

use std::ops::Range;

use aratu_reactive::untrack;
use aratu_scene::Rect;

use super::bindings::Binding;
use super::gestures::handlers::TapHandler;
use super::kept::hooks;
use super::labels::Label;
use super::nodes::NodeRef;
use super::{Host, with};
use crate::element::props::Prop;
use crate::rich::{Parts, Span, take_inks};
use crate::work;

const LINK_SLOP: f32 = 4.0;

pub(crate) struct Link {
    range: Range<usize>,
    tap: Option<TapHandler>,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct LinkRef {
    pub(super) text: NodeRef,
    pub(super) number: usize,
}

// The box of a line is one by a number that no link has.
const FIRST_BOX: usize = 1 << 31;
const SLOT_BITS: u32 = 24;

// What is told to assistive technologies apart from the element that it is a part of.
pub(super) fn id_of_part(element: NodeRef, part: usize) -> u64 {
    element.id() | (part as u64 + 1).min(0xff) << SLOT_BITS
}

pub(super) fn part_from_id(id: u64) -> (NodeRef, Option<usize>) {
    let number = (id >> SLOT_BITS & 0xff) as usize;
    let element = NodeRef::from_id(id & !(0xff << SLOT_BITS));
    (element, number.checked_sub(1))
}

impl Link {
    pub(super) fn new(range: Range<usize>, tap: TapHandler) -> Self {
        let tap = Some(tap);
        Self { range, tap }
    }
}

impl LinkRef {
    pub(super) fn is_box(self) -> bool {
        self.number >= FIRST_BOX
    }
}

impl Host {
    pub(super) fn show_parts(&mut self, node: usize, parts: Parts, bindings: &mut Vec<Binding>) {
        match parts {
            Parts::Spans(Prop::Fixed(mut spans)) => {
                untrack(|| spans.iter_mut().for_each(Span::read_inks));
                let inks = take_inks(&mut spans);
                self.set_spans(node, spans);
                if !inks.is_empty() {
                    bindings.push(Binding::SpanInks(node, inks));
                }
            }
            Parts::Spans(Prop::Reactive(spans)) => bindings.push(Binding::Spans(node, spans)),
            Parts::Composed(show) => bindings.push(Binding::Composed(node, show)),
        }
    }

    pub(super) fn set_spans(&mut self, node: usize, spans: Vec<Span>) {
        let label = self
            .labels
            .of_node
            .get(node)
            .and_then(|label| self.labels.all[label].as_mut());
        let (Some(label), Some(text)) = (label, self.labels.system.as_mut()) else {
            return;
        };
        let (mut content, mut looks) = (String::new(), Vec::with_capacity(spans.len()));
        let mut links = Vec::new();
        for span in spans {
            let start = content.len();
            content.push_str(&span.words);
            looks.push((content.len(), span.look));
            self.labels.grounds = span.grounds.or(self.labels.grounds);
            if let Some(tap) = span.tap {
                links.push(Link::new(start..content.len(), tap));
            }
        }
        let style = label.paragraph.style();
        text.set_spans(&mut label.paragraph, content, looks, style);
        self.links_changed(node, links, false);
        self.follow_spans(node);
    }

    pub(super) fn links_changed(&mut self, node: usize, links: Vec<Link>, has_boxes: bool) {
        work::note_text();
        let has_any = has_boxes || !links.is_empty();
        self.nodes.noted[node] |= has_any;
        if has_any {
            self.handlers.links.insert(node, links)
        } else {
            self.handlers.links.remove(&node)
        };
        if let Some(grounds) = self.labels.grounds {
            (grounds.note)(self, node);
        }
        self.pending.layout = true;
        self.nodes.tree.mark_dirty(node);
        self.touch(node);
    }

    pub(super) fn label_of(&self, node: usize) -> Option<&Label> {
        self.labels.all[self.labels.of_node.get(node)?].as_ref()
    }

    fn link_boxes(&self, link: LinkRef) -> Option<Vec<Rect>> {
        let node = link.text.node;
        let range = &self.handlers.links.get(&node)?.get(link.number)?.range;
        let label = self.label_of(node)?;
        let text = self.labels.system.as_ref()?;
        let [left, top] = self.labels.origin_in(node);
        let mut boxes = Vec::new();
        text.highlight(&label.paragraph, range.clone(), |rect| {
            boxes.push(rect.at(left + rect.x, top + rect.y));
        });
        Some(boxes)
    }

    pub(super) fn links_of(&self, node: usize) -> impl Iterator<Item = (LinkRef, Rect, &str)> {
        let text = self.node_ref(node);
        let label = self.labels.of_node.get(node);
        let is_seen = label.is_some_and(|label| self.labels.spots[label].bounds.w > 0.0);
        let links = self.handlers.links.get(&node).filter(|_| is_seen);
        let count = links.map_or(0, Vec::len);
        (0..count).filter_map(move |number| {
            let link = LinkRef { text, number };
            let boxes = self.link_boxes(link)?.into_iter();
            let around = boxes.reduce(|one, other| {
                let (x, y) = (one.x.min(other.x), one.y.min(other.y));
                let right = (one.x + one.w).max(other.x + other.w);
                let bottom = (one.y + one.h).max(other.y + other.h);
                Rect::new(x, y, right - x, bottom - y)
            })?;
            let label = self.label_of(node)?;
            let range = self.handlers.links.get(&node)?[number].range.clone();
            Some((link, around, &label.paragraph.text()[range]))
        })
    }

    pub(super) fn link_at(&self, node: usize, at: [f32; 2]) -> Option<LinkRef> {
        let links = self.handlers.links.get(&node)?;
        let text = self.node_ref(node);
        let hooks = self.kept.hooks;
        if let Some(line) = hooks.and_then(|hooks| (hooks.box_at)(self, node, at)) {
            let number = FIRST_BOX + line;
            return Some(LinkRef { text, number });
        }
        let [x, y] = self.to_content(self.containing_pane(node), at)?;
        let away = |link: LinkRef| {
            let of = |rect: Rect| {
                let across = (rect.x - x).max(x - rect.x - rect.w).max(0.0);
                across.max(rect.y - y).max(y - rect.y - rect.h)
            };
            let boxes = self.link_boxes(link)?.into_iter().map(of);
            boxes.reduce(f32::min).filter(|away| *away <= LINK_SLOP)
        };
        let links = (0..links.len()).map(|number| LinkRef { text, number });
        let near = links.filter_map(|link| Some((link, away(link)?)));
        let nearest = near.min_by(|(_, one), (_, other)| one.total_cmp(other));
        nearest.map(|(link, _)| link)
    }

    fn link_mut(&mut self, link: LinkRef) -> Option<&mut Link> {
        let held = self.is_alive(link.text);
        let links = self
            .handlers
            .links
            .get_mut(&link.text.node)
            .filter(|_| held)?;
        links.get_mut(link.number)
    }
}

pub(crate) fn tap_link(link: LinkRef) {
    if let Some(hooks) = hooks().filter(|_| link.is_box()) {
        return (hooks.tap_box)(link.text, link.number - FIRST_BOX);
    }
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
