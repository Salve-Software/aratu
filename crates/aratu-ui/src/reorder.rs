//! Lists whose rows are put in another order, or into another list, by holding and dragging them.

mod board;
mod carrier;
mod copy;
mod edges;
mod words;

use std::rc::Rc;

use aratu_layout::Axis;
use aratu_reactive::{Ignorable, Signal, context, on_cleanup, provide};

use crate::element::lists::overlay;
use crate::element_ref::{ElementRef, element_ref};
use crate::host::gestures::pans::PanAxis;
use crate::host::gestures::touched::HitTest;
use crate::host::row_places::{are_side_by_side, axis_of, runs_against_the_app};
use crate::{Element, Phrase, Spring, is_right_to_left};
use carrier::{Carrier, ListOfRows};
use words::Move;

pub use board::{Board, Slot};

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
        let carrier = Carrier::new(false, move |from, to| {
            on_move(from.index, to.index);
        });
        self.carried_by(&Rc::new(carrier)).0
    }

    /// Lets the rows of a list be held and put in another place of it, or into another list of the board.
    /// `list` is what the board calls this one: a number, a case of an enum or an id.
    pub fn reorderable_on<L: Clone + PartialEq + 'static>(self, board: Board<L>, list: L) -> Self {
        let (element, id) = self.carried_by(&board.carrier());
        board.name(id, list);
        element
    }

    /// Takes the rows that are let go over the element, as a list of the board with none of its own: a
    /// trash can, or a list that is closed. `on_move` hears of it only then, with an index of 0.
    pub fn drop_zone<L: Clone + PartialEq + 'static>(self, board: Board<L>, zone: L) -> Self {
        let (carrier, element) = (board.carrier(), element_ref());
        let id = carrier.add_zone(element);
        board.name(id, zone);
        on_cleanup(move || carrier.remove_zone(id));
        self.reference(element)
    }

    /// Makes an element inside of a row of a `reorderable` list take the row when it is dragged,
    /// without a hold.
    pub fn reorder_handle(self) -> Self {
        let Some(row) = context::<RowHandle>() else {
            return self;
        };
        let axis = match axis_of(row.list.element) {
            _ if row.carrier.is_of_a_board() => PanAxis::Any,
            Some(Axis::Horizontal) => PanAxis::Horizontal,
            _ => PanAxis::Vertical,
        };
        self.on_pan(axis, move |pan| row.carrier.take(&row.list, row.index, pan))
    }

    fn carried_by(self, carrier: &Rc<Carrier>) -> (Self, usize) {
        let mut list = None;
        let mut element = self.with_rows("reorderable", |rows| {
            let own = carrier.add_list(element_ref(), Rc::clone(&rows.build));
            rows.reordered = Some(own.element);
            let (carrier, shown) = (Rc::clone(carrier), Rc::clone(&own));
            rows.build = Rc::new(move |index| carrier.row(&shown, index));
            list = Some(own);
        });
        let Some(list) = list else {
            return (element, 0);
        };
        element.push_overlay(carrier.over_the_app(&list));
        (element, list.id)
    }
}

impl Carrier {
    // It is dragged by its copy from the moment that it is taken, as the row may go to another list.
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
        self.welcome(list, index);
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
        let element = list.element;
        let of_list = || (Rc::clone(self), Rc::clone(list));
        let row = [false, true].into_iter().fold(row, |row, is_forward| {
            let (carrier, list) = of_list();
            let step = move || carrier.step(&list, index, is_forward);
            row.accessibility_action(move || name_of_step(element, is_forward), step)
        });
        if !self.is_of_a_board() {
            return row;
        }
        let aside = [(Move::ToListBefore, false), (Move::ToListAfter, true)];
        aside.into_iter().fold(row, |row, (name, is_forward)| {
            let (carrier, list) = of_list();
            let step = move || carrier.step_aside(&list, index, is_forward);
            row.accessibility_action(move || name.text(), step)
        })
    }
}

fn name_of_step(list: ElementRef, is_forward: bool) -> &'static str {
    let goes_left = is_right_to_left() != runs_against_the_app(list);
    match (are_side_by_side(list), is_forward) {
        (false, false) => Phrase::MoveUp.text(),
        (false, true) => Phrase::MoveDown.text(),
        _ if is_forward == goes_left => Move::Left.text(),
        _ => Move::Right.text(),
    }
}
