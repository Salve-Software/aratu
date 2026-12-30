//! Lists whose rows are put in another order by holding and dragging them.

mod carrier;
mod copy;
mod edges;

use std::rc::Rc;

use aratu_reactive::{Ignorable, Signal, context, on_cleanup, provide};

use crate::element::lists::overlay;
use crate::element_ref::element_ref;
use crate::host::gestures::pans::PanAxis;
use crate::host::gestures::touched::HitTest;
use crate::{Element, Phrase, Spring};
use carrier::{Carrier, ListOfRows};

const MAKE_ROOM: Spring = Spring::new(3.5, 1.0);

struct RowHandle {
    carrier: Rc<Carrier>,
    list: Rc<ListOfRows>,
    index: Signal<usize>,
}

impl Element {
    /// Lets the rows of a `list_of`, or of a list with `keys`, be held and put in another order. As one
    /// passes another, `on_move` moves its item: `move |from, to| boats.move_item(from, to)`.
    pub fn reorderable<R: Ignorable>(self, on_move: impl Fn(usize, usize) -> R + 'static) -> Self {
        let carrier = Carrier::new(move |from, to| {
            on_move(from.index, to.index);
        });
        self.carried_by(&Rc::new(carrier))
    }

    /// Makes an element inside of a row of a `reorderable` list take the row when it is dragged,
    /// without a hold.
    pub fn reorder_handle(self) -> Self {
        let Some(row) = context::<RowHandle>() else {
            return self;
        };
        self.on_pan(PanAxis::Vertical, move |pan| {
            row.carrier.take(&row.list, row.index, pan);
        })
    }

    fn carried_by(self, carrier: &Rc<Carrier>) -> Self {
        let mut list = None;
        let mut element = self.with_rows("reorderable", |rows| {
            let own = carrier.add_list(element_ref(), Rc::clone(&rows.build));
            rows.reordered = Some(own.element);
            let (carrier, shown) = (Rc::clone(carrier), Rc::clone(&own));
            rows.build = Rc::new(move |index| carrier.row(&shown, index));
            list = Some(own);
        });
        if let Some(list) = list {
            element.push_overlay(carrier.over_the_app(&list));
        }
        element
    }
}

impl Carrier {
    // It is dragged by its copy from the moment that it is taken.
    fn over_the_app(self: &Rc<Self>, list: &Rc<ListOfRows>) -> Element {
        let [asked, copied, dragged, left] = [(); 4].map(|()| Rc::clone(self));
        let (id, shown) = (list.id, Rc::clone(list));
        on_cleanup(move || left.remove_list(id));
        overlay(
            move || asked.is_shown_by(id),
            move || copied.copy_of_row(&shown),
        )
        .reference(list.copy)
        .hit_test(HitTest::Nothing)
        .on_held_pan(move |pan| dragged.drag(pan))
    }

    fn row(self: &Rc<Self>, list: &Rc<ListOfRows>, index: Signal<usize>) -> Element {
        let [handled, dragged, hidden, left] = [(); 4].map(|()| Rc::clone(self));
        let [held_in, taken_from] = [(); 2].map(|()| Rc::clone(list));
        provide(RowHandle {
            carrier: handled,
            list: held_in,
            index,
        });
        on_cleanup(move || left.lose(index));
        let row = (list.build)(index)
            .into_box()
            .animate_layout_or(MAKE_ROOM)
            .fade_too(move || if hidden.is_away(index) { 0.0 } else { 1.0 })
            .on_held_pan(move |pan| dragged.take(&taken_from, index, pan));
        self.with_steps(row, list, index)
    }

    // For who does not drag it.
    fn with_steps(
        self: &Rc<Self>,
        row: Element,
        list: &Rc<ListOfRows>,
        index: Signal<usize>,
    ) -> Element {
        [false, true].into_iter().fold(row, |row, is_forward| {
            let (carrier, list) = (Rc::clone(self), Rc::clone(list));
            let step = move || carrier.step(&list, index, is_forward);
            row.accessibility_action(move || name_of_step(is_forward), step)
        })
    }
}

fn name_of_step(is_forward: bool) -> &'static str {
    if is_forward {
        Phrase::MoveDown.text()
    } else {
        Phrase::MoveUp.text()
    }
}
