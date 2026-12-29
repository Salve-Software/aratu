//! A lying bar for each name, as long as its amount.

use std::rc::Rc;

use aratu_ui::{Element, Rgba, Signal, column, row};

use super::legend::{PartsView, name_and};
use super::share_bar::MOVES;

const HEIGHT: f32 = 10.0;

pub(super) fn view(view: &PartsView) -> Element {
    let own = view.clone();
    let line = move |name: Signal<Rc<str>>| {
        let length = own.of_part(name, |whole, at| {
            let amounts = whole.parts.iter().map(|part| part.amount);
            let most = amounts.fold(f64::MIN_POSITIVE, f64::max);
            (whole.parts[at].amount / most) as f32
        });
        let color = own.of_part(name, |whole, at| Some(whole.color_of_all(at)));
        let bar = row()
            .height(HEIGHT)
            .radius(HEIGHT / 2.0)
            .width_fraction(length)
            .animate_layout(MOVES)
            .background(move || color().unwrap_or(Rgba::TRANSPARENT));
        let words = name_and(name, row().child(own.amount(name)));
        let line = column().gap(5.0).child(row().child(words)).child(bar);
        if own.is_for_taps {
            own.marked_when_tapped(name, line)
        } else {
            line.padding_vertical(5.0)
        }
    };
    column()
        .gap(4.0)
        .child(view.words_for_nothing())
        .each(view.names(), Rc::clone, line)
}
