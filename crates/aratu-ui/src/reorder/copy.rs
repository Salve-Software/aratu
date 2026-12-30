//! What is seen of a row that a finger holds: the row once more, over the app and a little nearer.

use std::cell::Cell;
use std::rc::Rc;

use aratu_reactive::{effect, owner, untrack};
use aratu_scene::Rgba;
use aratu_shell::Appearance;

use super::carrier::{Carrier, Held, ListOfRows};
use crate::element::decoration::Shadow;
use crate::host::row_places::{Ground, runs_against_the_app};
use crate::{Element, appearance, column, is_right_to_left, one_of};

const LIFTED_SCALE: f32 = 1.03;
const SHRINKS: f32 = 0.7;
const SHADOW_OPACITY: f32 = 0.28;
const LIGHT_IN_THE_DARK: f32 = 0.08;

impl Carrier {
    pub(super) fn copy_of_row(self: &Rc<Self>, list: &Rc<ListOfRows>) -> Element {
        let Some(held) = self.held.get_untracked() else {
            return column();
        };
        self.follow();
        let (all, [x, y]) = (self.held, self.at);
        let (rise, sunk) = (self.rise, self.sunk);
        let ground = move || all.with(|now| now.map_or(held.ground, |now| now.ground));
        let row = column()
            .absolute()
            .left(held.from[0])
            .top(held.from[1])
            .width(move || ground().row.w)
            .height(move || ground().row.h)
            .offset(move || [x.get() - held.from[0], y.get() - held.from[1]])
            .scale(move || (1.0 + (LIFTED_SCALE - 1.0) * rise.get()) * (1.0 - SHRINKS * sunk.get()))
            .opacity(move || 1.0 - sunk.get())
            .accessibility_hidden();
        let content = self.content_of_row(list, held).grow(1.0);
        let content = match (runs_against_the_app(list.element), is_right_to_left()) {
            (false, _) => content,
            (true, false) => content.right_to_left(),
            (true, true) => content.left_to_right(),
        };
        let light = (appearance() == Appearance::Dark).then(|| {
            let light = card(ground).rounded(held.ground);
            light.background(move || Rgba::WHITE.with_opacity(LIGHT_IN_THE_DARK * rise.get()))
        });
        if held.ground.is_whole_row() {
            return self.raise(row, held.ground).child(content).children(light);
        }
        row.child(self.raise(card(ground), held.ground))
            .child(column().relative().grow(1.0).child(content))
            .children(light.map(Element::relative))
    }

    // Not yet as it is made, which is in the middle of a frame: the app is not to change its lists there.
    fn follow(self: &Rc<Self>) {
        let (carrier, is_new) = (Rc::clone(self), Cell::new(true));
        effect(move || {
            if carrier.is_in_hand.get() {
                let _place = carrier.at.map(|at| at.get());
            }
            carrier.edges.wait();
            if !is_new.replace(false) {
                untrack(|| carrier.go_on());
            }
        });
        let carrier = Rc::clone(self);
        effect(move || carrier.feel(carrier.held.get()));
    }

    // It is made by the list that has the row now, and anew if the row is.
    fn content_of_row(self: &Rc<Self>, list: &Rc<ListOfRows>, held: Held) -> Element {
        let (asked, carrier, list) = (Rc::clone(self), Rc::clone(self), Rc::clone(list));
        let (id, last) = (list.id, Cell::new(held.index));
        let shown = move || {
            let own = asked.held.get().filter(|held| held.list == id);
            if let Some(own) = own {
                last.set(own.index);
            }
            last.get()
        };
        one_of(shown, move |index| {
            let content = column();
            if !index.is_alive() {
                return content;
            }
            carrier.content.set(owner());
            content.child((list.build)(index).grow(1.0))
        })
    }

    fn raise(&self, element: Element, ground: Ground) -> Element {
        let rise = self.rise;
        let shadow = move || Shadow {
            color: Rgba::BLACK.with_opacity(SHADOW_OPACITY * rise.get().clamp(0.0, 1.0)),
            blur: 18.0,
            offset: [0.0, 6.0],
            spread: 0.0,
        };
        (element.background(ground.color).shadow(shadow)).rounded(ground)
    }
}

fn card(ground: impl Fn() -> Ground + Copy + 'static) -> Element {
    column()
        .absolute()
        .left(move || ground().card.x)
        .top(move || ground().card.y)
        .width(move || ground().card.w)
        .height(move || ground().card.h)
}

impl Element {
    fn rounded(mut self, ground: Ground) -> Self {
        self.radii = ground.radii;
        self
    }
}
