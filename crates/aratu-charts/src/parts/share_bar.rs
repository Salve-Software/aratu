//! One bar of all the parts, with what each is under it.

use std::rc::Rc;

use aratu_components::theme;
use aratu_ui::{Element, Rgba, Signal, Spring, column, row};

use super::legend::PartsView;

const HEIGHT: f32 = 16.0;
const BETWEEN: f32 = 2.0;
const NARROWEST: f32 = 2.0;
pub(super) const MOVES: Spring = Spring::new(2.5, 1.0);

pub(super) fn view(view: &PartsView) -> Element {
    let own = view.clone();
    let part = move |name: Signal<Rc<str>>| {
        let share = own.of_part(name, |whole, at| whole.share(at) as f32);
        let color = own.of_part(name, |whole, at| Some(whole.color(at)));
        let is_none = own.of_part(name, |whole, at| whole.share(at) <= 0.0);
        row()
            .flex(share)
            .min_width(NARROWEST)
            .radius(2.0)
            .hidden(is_none)
            .animate_layout(MOVES)
            .background(move || color().unwrap_or(Rgba::TRANSPARENT))
    };
    let whole = view.whole;
    let ground = move || {
        let is_nothing = whole.with(|whole| whole.sum <= 0.0);
        theme::field().with_opacity(if is_nothing { 1.0 } else { 0.0 })
    };
    let bar = row()
        .height(HEIGHT)
        .shrink(0.0)
        .gap(BETWEEN)
        .radius(HEIGHT / 2.0)
        .clip()
        .accessibility_hidden()
        .each(view.names(), Rc::clone, part);
    column()
        .gap(10.0)
        .child(bar.background(ground))
        .child(view.words_for_nothing())
        .child(view.legend())
}
