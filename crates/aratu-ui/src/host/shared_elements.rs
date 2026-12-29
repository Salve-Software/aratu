//! `shared_element`: of the elements with a key only the one in front shows. It sets off from the
//! place of the one that showed before, and goes back to the one behind it as its screen leaves.

use std::cmp::Ordering;
use std::rc::Rc;

use aratu_reactive::{Scope, Signal, signal, untrack};
use aratu_scene::{Rect, Scene};
use rustc_hash::FxHashMap;

use super::bindings::{Binding, Motion};
use super::flights::{Flight, Origin};
use super::less_motion::is_asked;
use super::nodes::{NodeRef, ROOT};
use super::{Host, with};
use crate::Spring;
use crate::animation::spring_then;
use crate::element::motion::SharedSpec;
use crate::transition::Presence;

const UNSEEN_DISTANCE: f32 = 0.5;

struct SharedElement {
    key: Option<u64>,
    away: Signal<f32>,
    follows: Signal<Rc<[Presence]>>,
    spring: Spring,
    scope: Scope,
    is_aside: bool,
}

struct Departure {
    place: Rect,
    around: Vec<NodeRef>,
}

#[derive(Default)]
struct Sharing {
    elements: Vec<usize>,
    arriving: Vec<(usize, bool)>,
    shown: Option<usize>,
    left: Option<Departure>,
}

impl Sharing {
    fn forget(&mut self, node: usize) {
        self.elements.retain(|one| *one != node);
        self.arriving.retain(|(one, _)| *one != node);
        self.shown = self.shown.filter(|one| *one != node);
    }
}

#[derive(Default)]
pub(super) struct SharedElements {
    elements: FxHashMap<usize, SharedElement>,
    by_key: FxHashMap<u64, Sharing>,
    changed: Vec<u64>,
    are_moved: bool,
}

struct Course {
    node: NodeRef,
    away: Signal<f32>,
    follows: Signal<Rc<[Presence]>>,
    presences: Rc<[Presence]>,
    spring: Option<Spring>,
}

impl SharedElements {
    pub(super) fn is_empty(&self) -> bool {
        self.elements.is_empty()
    }

    pub(super) fn may_fly(&self) -> bool {
        self.are_moved || !self.changed.is_empty()
    }

    pub(super) fn nodes(&self) -> impl Iterator<Item = usize> + '_ {
        self.elements.keys().copied()
    }
}

impl SharedElement {
    // What it was in may be gone, with the signals of its transitions.
    fn follow_nothing(&self) {
        self.follows.set_untracked(Rc::from([]));
    }

    fn progress(&self) -> Motion {
        let (away, follows) = (self.away, self.follows);
        Motion::Progress(Box::new(move || {
            let there = |all: &Rc<[Presence]>| all.iter().map(Presence::read).product::<f32>();
            (1.0 - away.get()) * follows.with(there)
        }))
    }
}

impl Host {
    // One that is in flight goes on, with the new key and the new spring.
    pub(super) fn share_element(
        &mut self,
        node: usize,
        spec: SharedSpec,
        bindings: &mut Vec<Binding>,
    ) -> Motion {
        bindings.push(Binding::SharedKey(node, spec.key));
        if let Some(element) = self.shared.elements.get_mut(&node) {
            element.spring = spec.spring;
            return element.progress();
        }
        let scope = self.new_scope();
        let (away, follows) = scope.run(|| (signal(0.0), signal(Rc::from([]))));
        let element = SharedElement {
            key: None,
            away,
            follows,
            spring: spec.spring,
            scope,
            is_aside: self.is_aside(node) || is_asked(),
        };
        let progress = element.progress();
        self.shared.elements.insert(node, element);
        progress
    }

    pub(super) fn stop_sharing(&mut self, node: usize) {
        if !self.shared.elements.contains_key(&node) {
            return;
        }
        self.leave_shared_element(node);
        self.show_as_it_is(node);
    }

    fn show_as_it_is(&mut self, node: usize) {
        self.set_replaced(node, false);
        if let Some(own) = self.panes.moved.get(node) {
            self.panes[own].flight = None;
            self.place_again(own);
        }
    }

    pub(super) fn set_shared_key(&mut self, node: usize, key: u64) {
        let Some(element) = self.shared.elements.get_mut(&node) else {
            return;
        };
        let before = element.key.replace(key);
        if before == Some(key) || element.is_aside {
            return;
        }
        if let Some(before) = before {
            self.shared.changed.push(before);
            if let Some(sharing) = self.shared.by_key.get_mut(&before) {
                sharing.forget(node);
            }
        }
        self.shared.changed.push(key);
        let sharing = self.shared.by_key.entry(key).or_default();
        sharing.arriving.push((node, before.is_none()));
    }

    fn shared_elements_in(&self, root: usize) -> Vec<usize> {
        let is_inside = |node: &usize| {
            let mut around = std::iter::successors(Some(*node), |node| self.outward(*node));
            around.any(|node| node == root)
        };
        let elements = self.shared.elements.keys().copied();
        elements.filter(is_inside).collect()
    }

    pub(super) fn leave_shared_elements(&mut self, root: usize) {
        for node in self.shared_elements_in(root) {
            self.leave_shared_element(node);
        }
    }

    pub(super) fn set_shared_elements_aside(&mut self, root: usize) {
        for node in self.shared_elements_in(root) {
            let element = self.shared.elements.get_mut(&node);
            let element = element.filter(|element| !element.is_aside);
            let Some(element) = element else { continue };
            element.is_aside = true;
            element.follow_nothing();
            if let Some(key) = element.key {
                self.withdraw(node, key);
            }
            self.show_as_it_is(node);
        }
    }

    // They come as new ones do, each from the place of the one that shows. Those that were elsewhere are
    // there at once, and no longer come and go with what they were in.
    pub(super) fn bring_shared_elements(&mut self, root: usize) {
        if is_asked() {
            return;
        }
        for node in self.shared_elements_in(root) {
            let Some(element) = self.shared.elements.get_mut(&node) else {
                continue;
            };
            let (was_aside, key) = (std::mem::take(&mut element.is_aside), element.key);
            if !was_aside {
                element.follow_nothing();
                self.show_as_it_is(node);
            } else if let Some(key) = key {
                let sharing = self.shared.by_key.entry(key).or_default();
                sharing.arriving.push((node, true));
            }
            self.shared.changed.extend(key);
        }
    }

    pub(super) fn note_moved_elements(&mut self) {
        self.shared.are_moved |= !self.shared.elements.is_empty();
    }

    fn sort_moved_elements(&mut self) {
        let shared = self.shared.by_key.iter();
        let shared = shared.filter(|(_, sharing)| sharing.elements.len() > 1);
        let keys: Vec<u64> = shared.map(|(key, _)| *key).collect();
        for key in keys {
            let Some(sharing) = self.shared.by_key.get_mut(&key) else {
                continue;
            };
            let mut elements = std::mem::take(&mut sharing.elements);
            let front = elements.last().copied();
            elements.sort_by(|one, other| {
                if self.is_behind(*one, *other) {
                    Ordering::Less
                } else {
                    Ordering::Greater
                }
            });
            if elements.last().copied() != front {
                self.shared.changed.push(key);
            }
            self.shared.by_key.entry(key).or_default().elements = elements;
        }
    }

    fn leave_shared_element(&mut self, node: usize) {
        let Some(element) = self.shared.elements.remove(&node) else {
            return;
        };
        self.end_scope(element.scope);
        if let Some(key) = element.key.filter(|_| !element.is_aside) {
            self.withdraw(node, key);
        }
    }

    fn withdraw(&mut self, node: usize, key: u64) {
        let Some(mut sharing) = self.shared.by_key.remove(&key) else {
            return;
        };
        if sharing.shown == Some(node) {
            sharing.left = self.departure(node);
        }
        sharing.forget(node);
        for other in &sharing.elements {
            self.lose_origin(*other, node);
        }
        self.shared.by_key.insert(key, sharing);
        self.shared.changed.push(key);
    }

    fn departure(&self, node: usize) -> Option<Departure> {
        let own = self.panes.moved.get(node)?;
        let place = self.to_window_rect(own, self.stretched_box(node, self.view.2));
        let is_visible = place.w > 0.0 && place.h > 0.0;
        is_visible.then(|| Departure {
            place,
            around: self.nodes_around(node),
        })
    }

    fn lose_origin(&mut self, node: usize, gone: usize) {
        let Some(own) = self.panes.moved.get(node) else {
            return;
        };
        let flight = self.panes[own].flight.as_ref();
        let Some(flight) = flight.filter(|flight| flight.from == Origin::Element(gone)) else {
            return;
        };
        let place = self.origin_in(flight.from, flight.around).place;
        if let Some(flight) = &mut self.panes[own].flight {
            flight.from = Origin::Place(place);
        }
    }

    pub(super) fn end_flight(&mut self, node: usize) {
        let Some(own) = self.panes.moved.get(node) else {
            return;
        };
        let flight = self.panes[own].flight.as_ref();
        let ends = |flight: &Flight| flight.is_over() && matches!(flight.from, Origin::Place(_));
        if flight.is_some_and(|flight| ends(flight)) {
            self.panes[own].flight = None;
            self.panes.marks.ask_for_all_in(own);
            let element = self.shared.elements.get(&node);
            let key = element.and_then(|element| element.key);
            self.shared.changed.extend(key);
        }
    }

    fn plot_courses(&mut self, scene: &mut Scene) -> Vec<Course> {
        if std::mem::take(&mut self.shared.are_moved) {
            self.sort_moved_elements();
        }
        let mut changed = std::mem::take(&mut self.shared.changed);
        changed.sort_unstable();
        changed.dedup();
        let mut courses = Vec::new();
        for key in changed {
            let Some(mut sharing) = self.shared.by_key.remove(&key) else {
                continue;
            };
            courses.extend(self.plot_course(scene, &mut sharing));
            if !sharing.elements.is_empty() {
                self.shared.by_key.insert(key, sharing);
            }
        }
        courses
    }

    fn plot_course(&mut self, scene: &mut Scene, sharing: &mut Sharing) -> Option<Course> {
        let arriving = std::mem::take(&mut sharing.arriving);
        for (node, _) in &arriving {
            let mut others = sharing.elements.iter();
            let in_front = others.position(|other| !self.is_behind(*other, *node));
            let at = in_front.unwrap_or(sharing.elements.len());
            sharing.elements.insert(at, *node);
        }
        let front = *sharing.elements.last()?;
        for node in &sharing.elements {
            self.set_replaced(*node, *node != front);
        }
        let shown = sharing.shown.replace(front).filter(|shown| *shown != front);
        let is_new = shown.is_some() && arriving.contains(&(front, true));
        let left = sharing.left.take();
        let left = left.and_then(|left| self.origin_left(front, &left));
        let sets_off = is_new || left.is_some();
        let own = self.panes.moved.get(front)?;
        if !sets_off && self.is_in_flight(own) {
            return None;
        }

        let behind = sharing.elements.iter().rev().nth(1);
        let behind = behind.map(|node| {
            let around = self.common_pane(front, &self.nodes_around(*node));
            (Origin::Element(*node), around)
        });
        let Some((from, around)) = left.or(behind) else {
            self.panes[own].flight = None;
            self.panes.marks.ask_for_all_in(own);
            return None;
        };
        let presences = self.presences_within(own, around);
        let there: f32 = untrack(|| presences.iter().map(Presence::read).product());
        let springs = sets_off && there > 0.0;
        let element = self.shared.elements.get(&front)?;
        let course = Course {
            node: self.node_ref(front),
            away: element.away,
            follows: element.follows,
            presences: presences.into(),
            spring: Some(element.spring).filter(|_| springs),
        };
        if self.has_box(front) {
            self.separate_box(scene, front);
        }
        self.panes[own].flight = Some(Box::new(Flight {
            from,
            around,
            progress: 1.0,
        }));
        self.place_again(own);
        Some(course)
    }

    fn origin_left(&self, front: usize, left: &Departure) -> Option<(Origin, usize)> {
        let around = self.common_pane(front, &left.around);
        let place = self.to_content_rect(around, left.place)?;
        is_apart(place, self.settled(front, around).place).then_some((Origin::Place(place), around))
    }

    fn set_replaced(&mut self, node: usize, is_replaced: bool) {
        if let Some(own) = self.panes.moved.get(node)
            && self.panes[own].is_replaced != is_replaced
        {
            self.panes[own].is_replaced = is_replaced;
            self.place_again(own);
        }
    }

    pub(crate) fn outward(&self, node: usize) -> Option<usize> {
        let owner = self.overlays.owner(node);
        owner.or_else(|| self.around(node))
    }

    fn nodes_around(&self, node: usize) -> Vec<NodeRef> {
        let around = std::iter::successors(self.around(node), |node| self.around(*node));
        around.map(|node| self.node_ref(node)).collect()
    }

    fn around(&self, node: usize) -> Option<usize> {
        let leaving = || self.exiting_origin(node).map(|(container, _)| container);
        self.nodes.tree.parent(node).or_else(leaving)
    }

    fn common_pane(&self, node: usize, others: &[NodeRef]) -> usize {
        let around = std::iter::successors(self.around(node), |node| self.around(*node));
        let mut common = around.skip_while(|node| !others.contains(&self.node_ref(*node)));
        let pane =
            common.find_map(|node| self.panes.of_node.get(node).or(self.panes.moved.get(node)));
        pane.unwrap_or(0)
    }

    fn is_behind(&self, one: usize, other: usize) -> bool {
        let path = |node: usize| {
            let mut path: Vec<usize> = self.ancestors(Some(node)).collect();
            path.reverse();
            path
        };
        let height = |root: usize| match root {
            ROOT => 1,
            root if self.overlays.root_node() == Some(root) => 2,
            _ => 0,
        };
        let (one, other) = (path(one), path(other));
        if one[0] != other[0] {
            return height(one[0]) <= height(other[0]);
        }
        let shared = one.iter().zip(&other).take_while(|(a, b)| a == b).count();
        let (Some(one), Some(other)) = (one.get(shared), other.get(shared)) else {
            return one.len() < other.len();
        };
        let next = |node: &usize| self.nodes.tree.next_sibling(*node);
        std::iter::successors(next(one), next).any(|node| node == *other)
    }

    // Where one is goes with the place that it comes from, in another pane.
    pub(super) fn place_flights_again(&mut self) {
        for node in self.shared.elements.keys() {
            let own = self.panes.moved.get(*node);
            if let Some(own) = own.filter(|own| self.panes[*own].flight.is_some()) {
                self.panes.marks.ask(own);
            }
        }
    }

    pub(super) fn place_shared_elements_now(&mut self) {
        if self.shared.is_empty() {
            return;
        }
        self.panes.marks.ask_for_all_in_those_asked();
        for at in 0..self.panes.order.len() {
            let index = self.panes.order[at];
            if index != 0 {
                self.resolve_pane(index, self.view.2, true);
            }
        }
    }
}

fn is_apart(one: Rect, other: Rect) -> bool {
    let sides = |rect: Rect| [rect.x, rect.y, rect.w, rect.h];
    let mut sides = sides(one).into_iter().zip(sides(other));
    sides.any(|(one, other)| (one - other).abs() > UNSEEN_DISTANCE)
}

pub(super) fn start_flights(scene: &mut Scene) -> bool {
    let (courses, has_moved) = with(|host| {
        let is_pending = std::mem::take(&mut host.pending.scroll);
        let courses = host.plot_courses(scene);
        let has_moved = host.pending.scroll;
        host.pending.scroll |= is_pending;
        (courses, has_moved)
    });
    for course in courses {
        course.follows.update(|follows| *follows = course.presences);
        if let Some(spring) = course.spring {
            let node = course.node;
            course.away.set(1.0);
            spring_then(course.away, 0.0, None, spring, move || {
                with(|host| {
                    if host.is_alive(node) {
                        host.end_flight(node.node);
                    }
                });
            });
        }
    }
    has_moved
}
