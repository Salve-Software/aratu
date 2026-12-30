//! How a row that is held goes on as another one: in the next list, or in its own, filled anew.

use std::rc::Rc;
use std::time::Duration;

use aratu_reactive::{Signal, batch};

use super::{Carrier, Held, ListOfRows, Spot};
use crate::host::gestures::pans::pass_pan;
use crate::host::row_places::{Ground, ground_of, index_of_key, keep_mounted, key_at, row_of};
use crate::{after, clock, timer};

// A database may tell one list that the row is there only after it told the other that it is not.
const PATIENCE: Duration = Duration::from_millis(250);

impl Carrier {
    pub(super) fn fit_to_list(&self, held: Held) -> Held {
        let list = self.list(held.list);
        let row = list.and_then(|list| row_of(list.element, held.index));
        let Some(ground) = row.and_then(ground_of).filter(|ground| ground.row.w > 0.0) else {
            return held;
        };
        self.is_new_there.set(false);
        let before = held.ground;
        let ground = Ground {
            row: ground.row.at(before.row.x, before.row.y),
            ..ground
        };
        if ground == before {
            return held;
        }
        let kept = [ground.row.w / before.row.w, ground.row.h / before.row.h];
        let grip = [0, 1].map(|side| held.grip[side] * kept[side].min(1.0));
        let from = [0, 1].map(|side| held.from[side] + held.grip[side] - grip[side]);
        let now = Held {
            ground,
            from,
            grip,
            ..held
        };
        batch(|| {
            for (side, at) in self.at.into_iter().enumerate() {
                at.update(|at| *at += from[side] - held.from[side]);
            }
            self.held.set(Some(now));
        });
        now
    }

    // A row went, as its item did, or it is in another list now, which shows it in this same frame.
    pub(crate) fn lose(self: &Rc<Self>, index: Signal<usize>) {
        if !self.held.is_alive() {
            return;
        }
        let held = self.held.get_untracked();
        let Some(held) = held.filter(|held| held.index == index) else {
            return;
        };
        if let Some(content) = self.content.take() {
            content.freeze(&[]);
        }
        match self.ways_out {
            Some(ways) => (ways.lose)(self, held),
            None => self.put_down(),
        }
    }

    pub(super) fn wait_for_another_list(self: &Rc<Self>, held: Held) {
        let carrier = Rc::clone(self);
        timer::at(clock::now() + PATIENCE, move || {
            let is_sinking = carrier.sunk.is_alive() && carrier.sunk.get_untracked() > 0.0;
            if !is_sinking {
                carrier.look_for(&held);
            }
        });
    }

    pub(crate) fn welcome(self: &Rc<Self>, list: &ListOfRows, index: Signal<usize>) {
        let held = self.held.get_untracked();
        let is_sinking = self.sunk.get_untracked() > 0.0;
        let Some(held) = held.filter(|held| !held.index.is_alive() && !is_sinking) else {
            return;
        };
        if key_at(list.element, index.get_untracked()) != Some(held.key) {
            return;
        }
        let dragged = list.copy.target().unwrap_or(held.dragged);
        if dragged != held.dragged {
            pass_pan(held.dragged, dragged);
        }
        self.free_row(Some(held));
        keep_mounted(list.element, Some(index));
        self.found.set(None);
        self.is_new_there.set(true);
        let list = list.id;
        self.held.set(Some(Held {
            list,
            index,
            dragged,
            ..held
        }));
        if !self.is_in_hand.get_untracked() {
            let carrier = Rc::clone(self);
            after(Duration::ZERO, move || {
                if let Some(held) = carrier.held.get_untracked() {
                    carrier.land(&held, None);
                }
            });
        }
    }

    fn look_for(&self, lost: &Held) {
        if !self.held.is_alive() || self.held.get_untracked().as_ref() != Some(lost) {
            return;
        }
        let lists = self.lists.borrow().clone();
        let found = lists.iter().find_map(|list| {
            let index = index_of_key(list.element, lost.key)?;
            Some(Spot {
                list: list.id,
                index,
            })
        });
        self.found.set(found);
        match found {
            None => self.put_down(),
            Some(_) if self.is_in_hand.get_untracked() => self.go_on(),
            Some(_) => self.land(lost, None),
        }
    }
}
