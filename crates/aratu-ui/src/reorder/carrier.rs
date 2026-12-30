//! What a finger holds of a list. Its copy goes with the finger over the app, while the row is out of
//! sight in the list and the others make room for it.

mod landing;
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
use crate::host::row_places::{
    Ground, UnderCopy, axis_of, ground_of, keep_mounted, row_of, under_copy,
};
use crate::{Element, Spring};

const LAND: Spring = Spring::new(4.0, 1.0);
type BuildRow = Rc<dyn Fn(Signal<usize>) -> Element>;

#[derive(Clone, Copy, PartialEq)]
pub(super) struct Spot {
    pub(super) list: usize,
    pub(super) index: usize,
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

pub(super) struct Carrier {
    on_move: Box<dyn Fn(Spot, Spot)>,
    lists: RefCell<Vec<Rc<ListOfRows>>>,
    last_id: Cell<usize>,
    pub(super) held: Signal<Option<Held>>,
    pub(super) is_in_hand: Signal<bool>,
    pub(super) at: [Signal<f32>; 2],
    pub(super) rise: Signal<f32>,
    asked: Cell<Option<[Spot; 2]>>,
    felt: Cell<Option<Spot>>,
    pub(super) edges: Edges,
    pub(super) content: Cell<Option<Scope>>,
}

impl Carrier {
    pub(super) fn new(on_move: impl Fn(Spot, Spot) + 'static) -> Self {
        Self {
            on_move: Box::new(on_move),
            lists: RefCell::default(),
            last_id: Cell::new(0),
            held: signal(None),
            is_in_hand: signal(false),
            at: [(); 2].map(|()| signal(0.0)),
            rise: signal(0.0),
            asked: Cell::new(None),
            felt: Cell::new(None),
            edges: Edges::new(),
            content: Cell::new(None),
        }
    }

    fn next_id(&self) -> usize {
        self.last_id.set(self.last_id.get() + 1);
        self.last_id.get()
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

    pub(super) fn list(&self, id: usize) -> Option<Rc<ListOfRows>> {
        let lists = self.lists.borrow();
        lists.iter().find(|list| list.id == id).cloned()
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
        let axis = axis_of(list.element)?;
        let [x, y] = pass_pan(row, list.copy.target()?)?;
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
            goes: [Axis::Horizontal, Axis::Vertical].map(|way| way == axis),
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
        for moving in self.at {
            stop_animation(moving);
        }
        self.asked.set(None);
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
        } else {
            self.is_in_hand.set(false);
            self.land(&held, Some(on_its_way(pan.speed)));
        }
    }

    // Once for each change of the finger, and of what scrolls under it.
    pub(super) fn go_on(&self) {
        let Some(held) = self.held.get_untracked() else {
            return self.edges.rest();
        };
        let is_in_hand = self.is_in_hand.get_untracked();
        let hover = is_in_hand.then(|| self.hover(&held)).flatten();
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

    fn hover(&self, held: &Held) -> Option<Hover> {
        let spot = held.spot()?;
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

    fn make_room(&self, hover: &Hover) {
        let from = hover.spot;
        let to = Spot {
            index: hover.under.index_there,
            ..from
        };
        if from == to {
            self.asked.set(None);
        } else if self.asked.replace(Some([from, to])) != Some([from, to]) {
            unowned(|| batch(|| (self.on_move)(from, to)));
        }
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
