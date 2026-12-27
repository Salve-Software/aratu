//! What shows nodes that it does not hold, and may fade or close as it takes them away.

use std::cell::RefCell;
use std::rc::Rc;

use super::plan::{COLORS, Plan, notch};
use crate::{Element, Node, Signal, Transition, column, show, signal};

// Its content has a mark that reads what ends with it.
pub(super) struct Gate {
    is_open: Signal<bool>,
    turn: Signal<u32>,
    shows: Rc<RefCell<Vec<Node>>>,
    way: usize,
}

pub(super) const WAYS: usize = 3;

pub(super) fn that_goes(content: Element, way: usize) -> Element {
    match way {
        1 => content.transition(Transition::fade().slide([0.5, 0.0])),
        2 => content.transition(Transition::still().height_fraction(0.0)),
        _ => content,
    }
}

impl Gate {
    pub(super) fn new(plan: &Plan, shows: Vec<Node>, turn: Signal<u32>) -> Self {
        Self {
            is_open: signal(plan.is_open),
            turn,
            shows: Rc::new(RefCell::new(shows)),
            way: plan.way,
        }
    }

    pub(super) fn open(&self, is_open: bool) {
        self.is_open.set(is_open);
    }

    pub(super) fn show(&self, nodes: Vec<Node>) {
        *self.shows.borrow_mut() = nodes;
    }

    pub(super) fn element(&self) -> Element {
        let (turn, shows, way) = (self.turn, Rc::clone(&self.shows), self.way);
        let content = move || {
            let (own, nodes) = (signal(3), shows.borrow().clone());
            let color = move || {
                turn.get();
                COLORS[own.get()]
            };
            let content = column().child(notch(color));
            that_goes(nodes.into_iter().fold(content, Element::node), way)
        };
        show(self.is_open, content)
    }
}
