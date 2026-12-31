//! Tells what a finger or a screen reader touched by what a person would call it, to find the same on a screen
//! that is another one: that of a new version of the app, or of a phone with other letters.

use std::fmt;
use std::panic::Location;

use aratu_scene::{Rect, Scene};

use super::{Around, Host};
use crate::element::source::is_of_app;
use crate::host::links::{id_of_part, part_from_id};
use crate::host::read;

const LONGEST_NAME: usize = 60;
const MOST_AROUND: usize = 4;

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Touched {
    pub(crate) kind: String,
    pub(crate) name: String,
    pub(crate) around: String,
    pub(crate) place: String,
    pub(crate) frame: Rect,
}

impl fmt::Display for Touched {
    fn fmt(&self, out: &mut fmt::Formatter<'_>) -> fmt::Result {
        let Self {
            kind, name, place, ..
        } = self;
        if name.is_empty() {
            write!(out, "a {kind}")?;
        } else {
            write!(out, "the {kind} {name:?}")?;
        }
        if !place.is_empty() {
            write!(out, " ({place})")?;
        }
        Ok(())
    }
}

fn shortened(mut name: String) -> String {
    if let Some((end, _)) = name.char_indices().nth(LONGEST_NAME) {
        name.truncate(end);
        name.push('…');
    }
    name
}

pub(crate) fn touched(scene: &Scene, at: [f32; 2]) -> Option<Touched> {
    read(|host| {
        let node = host.target_at(scene, at)?;
        Some(host.describe_touched(node))
    })
}

pub(crate) fn with_id(id: u64) -> Option<Touched> {
    let (element, _) = part_from_id(id);
    read(|host| {
        let is_there = host.is_there(element);
        is_there.then(|| host.describe_touched(element.node))
    })
}

// The number of an element is another one in another build, as a tool of development has elements too.
pub(crate) fn find_id_again(was: &Touched, id: u64) -> Option<u64> {
    if was.name.is_empty() || with_id(id).is_some_and(|here| here.is_like(was)) {
        return Some(id);
    }
    let (_, part) = part_from_id(id);
    read(|host| {
        let (node, ..) = host.closest_to(was)?;
        let element = host.node_ref(node);
        Some(part.map_or(element.id(), |part| id_of_part(element, part)))
    })
}

pub(crate) fn is_tool_touched(scene: &Scene, [x, y]: [f32; 2]) -> bool {
    cfg!(debug_assertions)
        && read(|host| {
            let mut around = host.ancestors(host.node_at(scene, x, y));
            around.any(|node| host.nodes.sources[node].is_tool())
        })
}

pub(crate) fn find_again(scene: &Scene, was: &Touched, at: [f32; 2]) -> Option<[f32; 2]> {
    read(|host| {
        if was.name.is_empty() || host.is_still_at(scene, was, at) {
            return Some(at);
        }
        let (_, target, seen) = host.closest_to(was)?;
        Some(inside(seen, same_part(at, was.frame, target.frame)))
    })
}

fn middle(rect: Rect) -> [f32; 2] {
    [rect.x + rect.w / 2.0, rect.y + rect.h / 2.0]
}

fn same_part([x, y]: [f32; 2], was: Rect, is: Rect) -> [f32; 2] {
    let part = |at: f32, start: f32, length: f32| ((at - start) / length.max(1.0)).clamp(0.0, 1.0);
    [
        is.x + part(x, was.x, was.w) * is.w,
        is.y + part(y, was.y, was.h) * is.h,
    ]
}

fn inside(seen: Rect, [x, y]: [f32; 2]) -> [f32; 2] {
    let within = |at: f32, start: f32, length: f32| {
        let edge = (length / 2.0).min(1.0);
        at.clamp(start + edge, start + length - edge)
    };
    [within(x, seen.x, seen.w), within(y, seen.y, seen.h)]
}

impl Touched {
    fn is_like(&self, other: &Self) -> bool {
        (&self.kind, &self.name) == (&other.kind, &other.name)
    }

    fn likeness(&self, was: &Self) -> u8 {
        2 * u8::from(self.around == was.around) + u8::from(self.place == was.place)
    }

    fn distance(&self, was: &Self) -> f32 {
        let ([x, y], [was_x, was_y]) = (middle(self.frame), middle(was.frame));
        (x - was_x).hypot(y - was_y)
    }
}

impl Host {
    fn target_at(&self, scene: &Scene, [x, y]: [f32; 2]) -> Option<usize> {
        let node = self.node_at(scene, x, y)?;
        let mut around = self.ancestors(Some(node));
        Some(around.find(|node| self.is_target(*node)).unwrap_or(node))
    }

    fn is_still_at(&self, scene: &Scene, was: &Touched, at: [f32; 2]) -> bool {
        let here = self.target_at(scene, at);
        here.map(|node| self.describe_touched(node))
            .is_some_and(|here| here.is_like(was) && here.around == was.around)
    }

    fn closest_to(&self, was: &Touched) -> Option<(usize, Touched, Rect)> {
        let mut targets = Vec::new();
        for (node, around) in self.roots() {
            self.targets_inside(node, around, &mut targets);
        }
        let known = targets
            .into_iter()
            .map(|(node, seen)| (node, self.describe_touched(node), seen));
        let alike = known.filter(|(_, target, _)| target.is_like(was));
        alike.max_by(|(_, one, _), (_, other, _)| {
            let is_nearer = || other.distance(was).total_cmp(&one.distance(was));
            (one.likeness(was).cmp(&other.likeness(was))).then_with(is_nearer)
        })
    }

    // What a control of the framework is made of has the line on which the app made the control.
    fn place_of(&self, node: usize) -> Option<&'static Location<'static>> {
        let place = |node: usize| self.nodes.sources[node].place();
        let mut around = self.ancestors(Some(node)).filter_map(place);
        let of_app = around.find(|place| is_of_app(place.file()));
        of_app.or_else(|| place(node))
    }

    fn is_target(&self, node: usize) -> bool {
        let handlers = &self.handlers;
        let is_pressed = handlers.taps.contains_key(&node)
            || handlers.double_taps.contains_key(&node)
            || handlers.long_presses.contains_key(&node)
            || handlers.presses.contains_key(&node)
            || handlers.steps.contains_key(&node)
            || handlers.pans.contains_key(&node);
        is_pressed || self.fields.by_node.contains_key(&node)
    }

    fn name_for_people(&self, node: usize) -> String {
        if let Some(field) = self.fields.by_node.get(&node) {
            let name = self.given_name(node);
            return shortened(name.unwrap_or_else(|| field.placeholder().to_owned()));
        }
        shortened(
            self.given_name(node)
                .unwrap_or_else(|| self.inner_text(node)),
        )
    }

    fn describe_touched(&self, node: usize) -> Touched {
        let name = self.name_for_people(node);
        let outer = self.ancestors(self.nodes.tree.parent(node));
        let others = outer
            .take(MOST_AROUND)
            .map(|node| self.name_for_people(node));
        let around = others
            .into_iter()
            .find(|said| !said.is_empty() && *said != name);
        let place = self.place_of(node);
        let frame = self.to_window_rect(self.pane_of(node), self.nodes.frames[node]);
        Touched {
            kind: self.kind_of(node).to_owned(),
            name,
            around: around.unwrap_or_default(),
            place: place.map_or_else(String::new, |place| {
                format!("{}:{}", place.file(), place.line())
            }),
            frame,
        }
    }

    fn targets_inside(&self, node: usize, around: Around, found: &mut Vec<(usize, Rect)>) {
        let Some(own) = self.around_element(node, around) else {
            return;
        };
        let seen = own.context.visible_part(self.frame_from_start(node));
        if let Some(seen) = seen.filter(|_| self.is_target(node)) {
            found.push((node, seen));
        }
        let inside = self.around_children(node, own, 0);
        let list = self.list_with_rows_in(node);
        if let Some(rows) = list.and_then(|list| list.rows.as_ref()) {
            for (_, row) in rows.in_order() {
                self.targets_inside(row, inside, found);
            }
        } else {
            for child in self.nodes.tree.children(node) {
                self.targets_inside(child, inside, found);
            }
        }
    }
}
