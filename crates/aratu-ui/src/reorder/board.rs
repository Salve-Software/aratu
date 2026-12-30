//! Lists that share what a finger holds, so that a row goes from one to another.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_reactive::{Ignorable, Signal, signal};

use super::carrier::{Carrier, Spot, WaysOut};

/// A place on a `Board`: one of its lists, and an index in that.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Slot<L> {
    pub list: L,
    pub index: usize,
}

type Names<L> = Rc<RefCell<Vec<(usize, L)>>>;

struct Shared<L> {
    carrier: Rc<Carrier>,
    names: Names<L>,
}

/// Lists whose rows are held and dragged from one to another, as the cards of a kanban. Each is made
/// `reorderable_on` the board, and they can be anywhere on the screen.
pub struct Board<L: 'static>(Signal<Rc<Shared<L>>>);

impl<L> Clone for Board<L> {
    fn clone(&self) -> Self {
        *self
    }
}

impl<L> Copy for Board<L> {}

fn name_of<L: Clone>(names: &Names<L>, id: usize) -> Option<L> {
    let names = names.borrow();
    let named = names.iter().find(|(known, _)| *known == id);
    named.map(|(_, name)| name.clone())
}

impl<L: Clone + PartialEq + 'static> Board<L> {
    /// `on_move` takes an item out of one place and puts it into the other, while the finger still has it.
    /// It is called for each row that is passed, in a list and from one to another.
    pub fn new<R: Ignorable>(on_move: impl Fn(Slot<L>, Slot<L>) -> R + 'static) -> Self {
        let names = Names::default();
        let known = Rc::clone(&names);
        let place = move |spot: Spot| {
            let list = name_of(&known, spot.list)?;
            Some(Slot {
                list,
                index: spot.index,
            })
        };
        let carrier = Carrier::new(Some(WaysOut::OF_A_BOARD), move |from, to| {
            if let Some((from, to)) = place(from).zip(place(to)) {
                on_move(from, to);
            }
        });
        let carrier = Rc::new(carrier);
        Self(signal(Rc::new(Shared { carrier, names })))
    }

    /// Returns the list or the zone that a row is held over, as to light it up, or `None` while no finger
    /// has one. Reactive.
    pub fn held_over(self) -> Option<L> {
        let shared = self.0.get_untracked();
        name_of(&shared.names, shared.carrier.held_over()?)
    }

    pub(super) fn carrier(self) -> Rc<Carrier> {
        self.0.with_untracked(|shared| Rc::clone(&shared.carrier))
    }

    pub(super) fn name(self, id: usize, list: L) {
        self.0.with_untracked(|shared| {
            let mut names = shared.names.borrow_mut();
            names.retain(|(known, _)| shared.carrier.has(*known));
            names.push((id, list));
        });
    }
}
