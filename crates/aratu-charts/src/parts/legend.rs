//! What stands under a ring or a bar: a row for each part, with its color, its name and how much it is.

use std::rc::Rc;

use aratu_components::theme;
use aratu_ui::{
    Align, Element, Insets, Justify, Memo, Rgba, Signal, TextAlign, Weight, column, percent, row,
    show, text,
};

use super::whole::Whole;
use crate::words::Word;

const BESIDE: f32 = 6.0;
const ROOM_OF_A_PERCENTAGE: f32 = 40.0;
const LEAST_TO_TAP: f32 = 28.0;

type Name = Signal<Rc<str>>;

#[derive(Clone)]
pub(super) struct PartsView {
    pub(super) whole: Memo<Rc<Whole>>,
    pub(super) item: Signal<Option<usize>>,
    pub(super) write: Rc<dyn Fn(f64) -> String>,
    pub(super) is_for_taps: bool,
}

impl PartsView {
    pub(super) fn read(&self) -> Option<usize> {
        let item = self.item.get()?;
        self.whole.with(|whole| whole.part_of(item))
    }

    // A second tap on what is read ends it, and so does one on what has no item.
    pub(super) fn tap(&self, at: Option<usize>) {
        let item = at.and_then(|at| {
            self.whole
                .with_untracked(|whole| whole.parts[at].first_item)
        });
        let before = self.item.get_untracked();
        let item = item.filter(|_| item != before);
        if item != before {
            self.item.set(item);
        }
    }

    pub(super) fn names(&self) -> impl Fn() -> Vec<Rc<str>> + 'static {
        let whole = self.whole;
        let names = |whole: &Rc<Whole>| {
            let names = whole.parts.iter().map(|part| Rc::clone(&part.name));
            names.collect()
        };
        move || whole.with(names)
    }

    pub(super) fn of_part<R: Default + 'static>(
        &self,
        name: Name,
        read: impl Fn(&Whole, usize) -> R + 'static,
    ) -> impl Fn() -> R + 'static {
        let whole = self.whole;
        move || {
            whole.with(|whole| {
                let at = name.with(|name| whole.part_named(name));
                at.map(|at| read(whole, at)).unwrap_or_default()
            })
        }
    }

    pub(super) fn amount(&self, name: Name) -> Element {
        let write = Rc::clone(&self.write);
        let amount = self.of_part(name, move |whole, at| write(whole.parts[at].amount));
        words(amount).weight(Weight::MEDIUM).tabular_figures()
    }

    pub(super) fn words_for_nothing(&self) -> Element {
        let whole = self.whole;
        let is_nothing = move || whole.with(|whole| whole.sum <= 0.0);
        show(is_nothing, || {
            words(|| Word::NoData.text().to_owned()).color(theme::muted_text)
        })
    }

    pub(super) fn tapped(&self, name: Name) -> impl FnMut() + 'static {
        let view = self.clone();
        move || {
            let named = |whole: &Rc<Whole>| name.with_untracked(|name| whole.part_named(name));
            view.tap(view.whole.with_untracked(named));
        }
    }

    pub(super) fn ground(&self, name: Name) -> impl Fn() -> Rgba + 'static {
        let view = self.clone();
        move || {
            let is_read = view.read().is_some_and(|at| {
                let named = |whole: &Rc<Whole>| name.with(|name| whole.part_named(name));
                view.whole.with(named) == Some(at)
            });
            theme::text().with_opacity(if is_read { 0.08 } else { 0.0 })
        }
    }

    pub(super) fn legend(&self) -> Element {
        let view = self.clone();
        column().each(self.names(), Rc::clone, move |name| view.row_of(name))
    }

    fn row_of(&self, name: Name) -> Element {
        let color = self.of_part(name, |whole, at| Some(whole.color(at)));
        let square = row()
            .size(10.0, 10.0)
            .shrink(0.0)
            .radius(3.0)
            .background(move || color().unwrap_or(Rgba::TRANSPARENT));
        let share = |whole: &Whole, at: usize| {
            let percentages = whole.percentages();
            percent(f64::from(percentages[at]) / 100.0)
        };
        let share = self.of_part(name, share);
        let share = words(share)
            .color(theme::muted_text)
            .tabular_figures()
            .min_width(ROOM_OF_A_PERCENTAGE)
            .text_align(TextAlign::End);
        let amounts = row().gap(8.0).child(self.amount(name)).child(share);
        let line = row()
            .align(Align::Center)
            .gap(8.0)
            .child(square)
            .child(name_and(name, amounts));
        self.marked_when_tapped(name, line)
    }

    pub(super) fn marked_when_tapped(&self, name: Name, line: Element) -> Element {
        let beside = Insets {
            left: -BESIDE,
            right: -BESIDE,
            ..Insets::default()
        };
        line.min_height(LEAST_TO_TAP)
            .padding_vertical(5.0)
            .padding_horizontal(BESIDE)
            .margin_edges(beside)
            .radius(6.0)
            .background(self.ground(name))
            .on_tap(self.tapped(name))
    }
}

fn words(words: impl Fn() -> String + 'static) -> Element {
    text(words).font_size(15.0).color(theme::text)
}

// A name and how much it is, which goes under it where a line has no room for both.
pub(super) fn name_and(name: Name, amount: Element) -> Element {
    row()
        .flex(1.0)
        .wrap()
        .column_gap(12.0)
        .child(words(move || name.get().to_string()).grow(1.0))
        .child(amount.grow(1.0).justify(Justify::End))
}
