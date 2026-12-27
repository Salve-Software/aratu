//! The sheets that are open, each over those that opened before it. One that recedes gets smaller
//! as the next comes to its whole height, and only one is in sight over the last: it comes up to
//! where the first began, and those under it go down behind it. The app gets the color of the first
//! sheet and no more, and a sheet under another one gets a color of its own.

use std::ptr;
use std::rc::Rc;

use aratu_ui::{Rgba, Signal, light_dark, on_cleanup, signal, unowned};

use super::rise::Rise;

const IN_SIGHT: f32 = 10.0;
const NARROWER_BY: f32 = 32.0;
const SHADE: [Rgba; 2] = [Rgba::new(0, 0, 0, 31), Rgba::new(0, 0, 0, 73)];

type OpenSheets = Signal<Vec<Rc<Rise>>>;

thread_local! {
    static OPEN: OpenSheets = unowned(|| signal(Vec::new()));
}

fn open_sheets() -> OpenSheets {
    OPEN.with(|open| *open)
}

pub(super) fn shade() -> Rgba {
    light_dark(SHADE[0], SHADE[1])()
}

fn most<'a>(sheets: impl Iterator<Item = &'a Rc<Rise>>, of: impl Fn(&Rise) -> f32) -> f32 {
    sheets.map(|sheet| of(sheet)).fold(0.0, f32::max)
}

impl Rise {
    // An app that ends as its process does leaves its open sheets to the next one of a test.
    pub(super) fn join_open_sheets(self: &Rc<Self>) {
        open_sheets().update(|open| {
            open.retain(|one| one.hidden.is_alive());
            open.push(Rc::clone(self));
        });
        let own = Rc::clone(self);
        on_cleanup(move || open_sheets().update(|open| open.retain(|one| !Rc::ptr_eq(one, &own))));
    }

    fn is_other(&self, one: &Rc<Self>) -> bool {
        !ptr::eq(Rc::as_ptr(one), self)
    }

    fn most_over(&self, of: impl Fn(&Self) -> f32) -> f32 {
        let sheets = open_sheets();
        sheets.with(|open| most(open.iter().rev().take_while(|one| self.is_other(one)), of))
    }

    fn most_under(&self, of: impl Fn(&Self) -> f32) -> f32 {
        let sheets = open_sheets();
        sheets.with(|open| most(open.iter().take_while(|one| self.is_other(one)), of))
    }

    fn shown_part(&self) -> f32 {
        (1.0 - self.hidden.get()).clamp(0.0, 1.0)
    }

    fn covering_part(&self) -> f32 {
        (1.0 - self.places.not_covering()).clamp(0.0, 1.0)
    }

    fn receding_part(&self) -> f32 {
        if self.look.recedes {
            self.covering_part()
        } else {
            0.0
        }
    }

    pub(super) fn dims_app(&self) -> f32 {
        (self.shown_part() - self.most_under(Self::receding_part)).max(0.0)
    }

    pub(super) fn is_shaded(&self) -> f32 {
        if self.look.recedes {
            self.most_over(Self::shown_part)
        } else {
            0.0
        }
    }

    pub(super) fn starts_lower_by(&self) -> f32 {
        IN_SIGHT * self.most_under(Self::receding_part)
    }

    fn is_behind(&self) -> f32 {
        if self.look.recedes {
            self.wholeness() * self.most_over(|over| over.wholeness() * over.covering_part())
        } else {
            0.0
        }
    }

    pub(super) fn narrowed_by_the_next(&self, width: f32) -> f32 {
        1.0 - self.is_behind() * NARROWER_BY / width.max(NARROWER_BY)
    }

    pub(super) fn raised_in_stack(&self) -> f32 {
        let is_behind = self.is_behind();
        if is_behind == 0.0 {
            return 0.0;
        }
        let is_under_two = self.most_over(|over| over.is_behind() * over.covering_part());
        is_behind * (self.starts_lower_by() - IN_SIGHT * is_under_two)
    }
}
