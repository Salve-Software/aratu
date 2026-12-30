//! What a finger holds of a list or of a board. Its copy goes with the finger over the app, while the
//! row is out of sight in the list and the others make room for it.

mod landing;
mod passage;
mod steps;

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_layout::Axis;
use aratu_reactive::{Scope, Signal, batch, signal, unowned};
use aratu_scene::Rect;
use aratu_shell::{Haptic, haptic};

use super::edges::Edges;
use crate::animation::{spring, stop_animation};
use crate::element_ref::{ElementRef, element_ref};
use crate::host::gestures::pans::{Pan, PanPhase, pass_pan};
use crate::host::nodes::NodeRef;
use crate::host::row_places::{
    Ground, UnderCopy, flow_of, ground_of, index_to_enter, keep_mounted, key_at, row_of, under_copy,
};
use crate::{Element, Spring};

const LAND: Spring = Spring::new(4.0, 1.0);
// By how much another list has to be nearer. A finger that trembles between two of them would have
// the row go to and fro.
const NEARER: f32 = 12.0;

type BuildRow = Rc<dyn Fn(Signal<usize>) -> Element>;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Spot {
    pub(super) list: usize,
    pub(super) index: usize,
}

struct Zone {
    id: usize,
    element: ElementRef,
}

pub(super) struct ListOfRows {
    pub(super) id: usize,
    pub(super) element: ElementRef,
    pub(super) copy: ElementRef,
    pub(super) build: BuildRow,
}

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Held {
    pub(super) list: usize,
    pub(super) index: Signal<usize>,
    pub(super) ground: Ground,
    pub(super) from: [f32; 2],
    pub(super) grip: [f32; 2],
    dragged: NodeRef,
    key: u64,
    goes: [bool; 2],
}

impl Held {
    fn spot(&self) -> Option<Spot> {
        self.index.is_alive().then(|| Spot {
            list: self.list,
            index: self.index.get_untracked(),
        })
    }
}

pub(super) struct Hover {
    pub(super) held: Held,
    pub(super) list: ElementRef,
    pub(super) copy: Rect,
    pub(super) under: UnderCopy,
    spot: Spot,
}

// What a row does that leaves its list. Only `Board` names it, so that other apps have none of it.
#[derive(Clone, Copy)]
pub(super) struct WaysOut {
    zone_under: fn(&Carrier, &Held) -> Option<usize>,
    sink_into: fn(&Carrier, usize, &Held),
    spot_under: fn(&Carrier, &Hover) -> Option<Spot>,
    lose: fn(&Rc<Carrier>, Held),
    pub(super) welcome: fn(&Rc<Carrier>, &ListOfRows, Signal<usize>),
    fit_to_list: fn(&Carrier, Held) -> Held,
    pub(super) offer_lists: fn(&Rc<Carrier>, Element, &Rc<ListOfRows>, Signal<usize>) -> Element,
}

impl WaysOut {
    pub(super) const OF_A_BOARD: Self = Self {
        zone_under: Carrier::zone_under,
        sink_into: Carrier::sink_into,
        spot_under: Carrier::spot_under,
        lose: Carrier::wait_for_another_list,
        welcome: Carrier::welcome,
        fit_to_list: Carrier::fit_to_list,
        offer_lists: Carrier::offer_lists,
    };
}

pub(super) struct Carrier {
    pub(super) ways_out: Option<WaysOut>,
    on_move: Box<dyn Fn(Spot, Spot)>,
    lists: RefCell<Vec<Rc<ListOfRows>>>,
    zones: RefCell<Vec<Zone>>,
    last_id: Cell<usize>,
    pub(super) held: Signal<Option<Held>>,
    pub(super) is_in_hand: Signal<bool>,
    pub(super) at: [Signal<f32>; 2],
    pub(super) rise: Signal<f32>,
    pub(super) sunk: Signal<f32>,
    over_zone: Signal<Option<usize>>,
    asked: Cell<Option<[Spot; 2]>>,
    found: Cell<Option<Spot>>,
    felt: Cell<Option<Spot>>,
    is_new_there: Cell<bool>,
    pub(super) edges: Edges,
    pub(super) content: Cell<Option<Scope>>,
}

impl Carrier {
    pub(super) fn new(ways_out: Option<WaysOut>, on_move: impl Fn(Spot, Spot) + 'static) -> Self {
        Self {
            ways_out,
            on_move: Box::new(on_move),
            lists: RefCell::default(),
            zones: RefCell::default(),
            last_id: Cell::new(0),
            held: signal(None),
            is_in_hand: signal(false),
            at: [(); 2].map(|()| signal(0.0)),
            rise: signal(0.0),
            sunk: signal(0.0),
            over_zone: signal(None),
            asked: Cell::new(None),
            found: Cell::new(None),
            felt: Cell::new(None),
            is_new_there: Cell::new(false),
            edges: Edges::new(),
            content: Cell::new(None),
        }
    }

    fn next_id(&self) -> usize {
        self.last_id.set(self.last_id.get() + 1);
        self.last_id.get()
    }

    pub(super) fn add_zone(&self, element: ElementRef) -> usize {
        let id = self.next_id();
        self.zones.borrow_mut().push(Zone { id, element });
        id
    }

    pub(super) fn remove_zone(&self, id: usize) {
        self.zones.borrow_mut().retain(|zone| zone.id != id);
    }

    pub(super) fn add_list(&self, element: ElementRef, build: BuildRow) -> Rc<ListOfRows> {
        let list = Rc::new(ListOfRows {
            id: self.next_id(),
            element,
            copy: element_ref(),
            build,
        });
        self.lists.borrow_mut().push(Rc::clone(&list));
        list
    }

    pub(super) fn remove_list(&self, id: usize) {
        self.lists.borrow_mut().retain(|list| list.id != id);
    }

    pub(super) fn has(&self, id: usize) -> bool {
        let is_list = self.lists.borrow().iter().any(|list| list.id == id);
        is_list || self.zones.borrow().iter().any(|zone| zone.id == id)
    }

    pub(super) fn list(&self, id: usize) -> Option<Rc<ListOfRows>> {
        let lists = self.lists.borrow();
        lists.iter().find(|list| list.id == id).cloned()
    }

    pub(super) fn held_over(&self) -> Option<usize> {
        let (is_in_hand, zone) = (self.is_in_hand.get(), self.over_zone.get());
        let list = self.held.with(|held| held.map(|held| held.list));
        zone.or(list).filter(|_| is_in_hand)
    }

    pub(super) fn is_shown_by(&self, list: usize) -> bool {
        self.held
            .with(|held| held.is_some_and(|held| held.list == list))
    }

    pub(super) fn is_away(&self, index: Signal<usize>) -> bool {
        self.held
            .with(|held| held.is_some_and(|held| held.index == index))
    }

    pub(super) fn take(&self, list: &ListOfRows, index: Signal<usize>, pan: Pan) {
        let is_free = !self.is_in_hand.get_untracked();
        if is_free && pan.phase == PanPhase::Moved && self.lift(list, index).is_some() {
            haptic(Haptic::Medium);
        }
    }

    fn lift(&self, list: &ListOfRows, index: Signal<usize>) -> Option<()> {
        let row = row_of(list.element, index)?;
        let ground = ground_of(row)?;
        let spot = Spot {
            list: list.id,
            index: index.get_untracked(),
        };
        let key = key_at(list.element, spot.index)?;
        let flow = flow_of(list.element)?;
        let goes_anywhere = self.ways_out.is_some() || flow.is_grid;
        let dragged = list.copy.target()?;
        let [x, y] = pass_pan(row, dragged)?;
        let from = [ground.row.x, ground.row.y];
        self.begin_anew();
        self.felt.set(Some(spot));
        keep_mounted(list.element, Some(index));
        for (at, from) in self.at.into_iter().zip(from) {
            at.set(from);
        }
        let held = Held {
            list: list.id,
            index,
            ground,
            from,
            grip: [x - from[0], y - from[1]],
            dragged,
            key,
            goes: [Axis::Horizontal, Axis::Vertical].map(|way| goes_anywhere || way == flow.axis),
        };
        batch(|| {
            self.held.set(Some(held));
            self.is_in_hand.set(true);
        });
        spring(self.rise, 1.0, LAND);
        Some(())
    }

    fn begin_anew(&self) {
        self.free_row(self.held.get_untracked());
        for moving in [self.at[0], self.at[1], self.sunk] {
            stop_animation(moving);
        }
        self.sunk.set(0.0);
        self.over_zone.set(None);
        self.asked.set(None);
        self.found.set(None);
        self.is_new_there.set(false);
        self.edges.begin();
    }

    pub(super) fn drag(&self, pan: Pan) {
        let held = self.held.get_untracked();
        let Some(held) = held.filter(|_| self.is_in_hand.get_untracked()) else {
            return;
        };
        let on_its_way =
            |by: [f32; 2]| [0, 1].map(|side| if held.goes[side] { by[side] } else { 0.0 });
        if pan.phase == PanPhase::Moved {
            let by = on_its_way(pan.by);
            batch(|| {
                for (side, at) in self.at.into_iter().enumerate() {
                    at.set(held.from[side] + by[side]);
                }
            });
            return;
        }
        let zone = self.over_zone.get_untracked();
        self.is_in_hand.set(false);
        let zone = zone.filter(|_| pan.phase == PanPhase::Released);
        match self.ways_out.zip(zone) {
            Some((ways, zone)) => (ways.sink_into)(self, zone, &held),
            None => self.land(&held, Some(on_its_way(pan.speed))),
        }
    }

    // Once for each change of the finger, and of what scrolls under it.
    pub(super) fn go_on(&self) {
        let Some(held) = self.held.get_untracked() else {
            return self.edges.rest();
        };
        let held = match self.ways_out {
            Some(ways) if self.is_new_there.get() => (ways.fit_to_list)(self, held),
            _ => held,
        };
        let is_in_hand = self.is_in_hand.get_untracked();
        let ways = self.ways_out.filter(|_| is_in_hand);
        let zone = ways.and_then(|ways| (ways.zone_under)(self, &held));
        self.over_zone.set(zone);
        let is_over_lists = is_in_hand && zone.is_none();
        let hover = is_over_lists.then(|| self.hover(&held)).flatten();
        if self.edges.is_turning() {
            let list = self.list(held.list).and_then(|list| list.element.target());
            self.edges.follow_page(list);
        }
        let still_moves = self.edges.keep_scrolling(hover.as_ref());
        if let Some(hover) = hover {
            self.make_room(&hover);
        } else if still_moves && !is_in_hand {
            self.land(&held, None);
        }
    }

    // The finger counts, as a zone is mostly smaller than what comes to it.
    fn zone_under(&self, held: &Held) -> Option<usize> {
        let zones = self.zones.borrow();
        if zones.is_empty() {
            return None;
        }
        let at = [0, 1].map(|side| self.at[side].get_untracked() + held.grip[side]);
        let is_under = |zone: &&Zone| {
            let frame = zone.element.frame();
            frame.is_some_and(|frame| frame.contains(at[0], at[1]))
        };
        zones.iter().rfind(is_under).map(|zone| zone.id)
    }

    fn hover(&self, held: &Held) -> Option<Hover> {
        let spot = self.spot_of(held)?;
        let list = self.list(spot.list)?.element;
        let [x, y] = self.at.map(Signal::get_untracked);
        let copy = held.ground.row.at(x, y);
        Some(Hover {
            held: *held,
            spot,
            list,
            copy,
            under: under_copy(list, spot.index, copy)?,
        })
    }

    fn spot_of(&self, held: &Held) -> Option<Spot> {
        held.spot().or_else(|| self.found.get())
    }

    fn make_room(&self, hover: &Hover) {
        let from = hover.spot;
        let to = match self.ways_out {
            None => Spot {
                index: hover.under.index_there,
                ..from
            },
            Some(ways) => match (ways.spot_under)(self, hover) {
                Some(to) => to,
                None => return,
            },
        };
        if from == to {
            self.asked.set(None);
        } else if self.asked.replace(Some([from, to])) != Some([from, to]) {
            unowned(|| batch(|| (self.on_move)(from, to)));
        }
    }

    fn spot_under(&self, hover: &Hover) -> Option<Spot> {
        let list = self.nearest_list(hover.copy, hover.spot.list)?;
        let index = if list.id == hover.spot.list {
            hover.under.index_there
        } else {
            index_to_enter(list.element, hover.copy)
        };
        Some(Spot {
            list: list.id,
            index,
        })
    }

    fn nearest_list(&self, copy: Rect, own: usize) -> Option<Rc<ListOfRows>> {
        let lists = self.lists.borrow();
        if let [only] = lists.as_slice() {
            return Some(Rc::clone(only));
        }
        let middle = [copy.x + copy.w / 2.0, copy.y + copy.h / 2.0];
        let distance = |list: &ListOfRows| {
            let Rect { x, y, w, h } = list.element.frame()?;
            let apart = [(x, w, middle[0]), (y, h, middle[1])].map(|(start, length, at)| {
                let is_before = start - at;
                is_before.max(at - start - length).max(0.0)
            });
            let ahead = if list.id == own { NEARER } else { 0.0 };
            let is_there = w > 0.0 || h > 0.0;
            is_there.then(|| apart[0] + apart[1] - ahead)
        };
        let near = lists
            .iter()
            .filter_map(|list| Some((distance(list)?, list)));
        let nearest = near.min_by(|(one, _), (other, _)| one.total_cmp(other));
        nearest.map(|(_, list)| Rc::clone(list))
    }

    pub(super) fn feel(&self, held: Option<Held>) {
        let spot = held.filter(|held| held.index.is_alive());
        let spot = spot.map(|held| Spot {
            list: held.list,
            index: held.index.get(),
        });
        let has_moved = spot.is_some() && self.felt.replace(spot) != spot;
        if has_moved && self.is_in_hand.get_untracked() {
            haptic(Haptic::Selection);
        }
    }
}
