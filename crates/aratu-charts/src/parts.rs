//! Parts of a whole: a ring, one bar of all of them, or a bar for each.

mod bar_list;
mod donut;
mod legend;
mod share_bar;
mod whole;

use std::rc::Rc;

use aratu_ui::{Element, IntoItems, Items, Rgba, Signal, memo, signal};

use crate::look::written_plainly;
use crate::value::Measured;
use legend::PartsView;
use whole::Whole;

type Reader<T, R> = Box<dyn Fn(&T) -> R>;

#[derive(Clone, Copy, PartialEq, Eq)]
enum Shape {
    Donut,
    ShareBar,
    BarList,
}

/// A chart of parts that is being described. It becomes an element when it is given to a parent.
#[must_use = "a chart does nothing until it is a child of an element"]
pub struct Parts<T> {
    items: Items<T>,
    part: Reader<T, (String, f64)>,
    color: Option<Reader<T, Rgba>>,
    shape: Shape,
    pub(crate) look: PartsLook,
}

#[derive(Default)]
pub(crate) struct PartsLook {
    pub(crate) write: Option<Box<dyn Fn(f64) -> String>>,
    pub(crate) selected: Option<Signal<Option<usize>>>,
    pub(crate) middle: Option<Element>,
}

/// A ring of parts, with their names, amounts and percentages under it, or beside it where there is room.
/// Those with one name are one part, and more than eight are seven and the rest.
pub fn donut_chart<T: 'static, N: Into<String>, V: Measured, Kind>(
    items: impl IntoItems<T, Kind>,
    part: impl Fn(&T) -> (N, V) + 'static,
) -> Parts<T> {
    Parts::new(Shape::Donut, items.into_items(), part)
}

/// One bar of parts, with their names, amounts and percentages under it: what a phone's storage is full of.
pub fn share_bar<T: 'static, N: Into<String>, V: Measured, Kind>(
    items: impl IntoItems<T, Kind>,
    part: impl Fn(&T) -> (N, V) + 'static,
) -> Parts<T> {
    Parts::new(Shape::ShareBar, items.into_items(), part)
}

/// A bar that lies for each of the names, with its amount. It is for names that are long, or more than have
/// room under `bars`.
pub fn bar_list<T: 'static, N: Into<String>, V: Measured, Kind>(
    items: impl IntoItems<T, Kind>,
    part: impl Fn(&T) -> (N, V) + 'static,
) -> Parts<T> {
    Parts::new(Shape::BarList, items.into_items(), part)
}

impl<T: 'static> Parts<T> {
    fn new<N: Into<String>, V: Measured>(
        shape: Shape,
        items: Items<T>,
        part: impl Fn(&T) -> (N, V) + 'static,
    ) -> Self {
        Self {
            items,
            part: Box::new(move |item| {
                let (name, amount) = part(item);
                (name.into(), amount.read())
            }),
            color: None,
            shape,
            look: PartsLook::default(),
        }
    }

    /// Gives each part a color of its own, instead of the next of the eight.
    pub fn color(mut self, color: impl Fn(&T) -> Rgba + 'static) -> Self {
        self.color = Some(Box::new(color));
        self
    }

    /// Writes the amounts in another way than as numbers: `.written_as(|value| money(value, "BRL"))`.
    pub fn written_as(mut self, write: impl Fn(f64) -> String + 'static) -> Self {
        self.look.write = Some(Box::new(write));
        self
    }

    /// Tells a signal which of the items a finger tapped, for the page to show it. A second tap ends it.
    pub fn selected(mut self, item: Signal<Option<usize>>) -> Self {
        self.look.selected = Some(item);
        self
    }

    /// Puts an element in the middle of a `donut_chart`, instead of the sum or the part that is tapped.
    pub fn middle(mut self, element: impl Into<Element>) -> Self {
        self.look.middle = Some(element.into());
        self
    }
}

impl<T: 'static> From<Parts<T>> for Element {
    fn from(parts: Parts<T>) -> Self {
        let Parts {
            items,
            part,
            color,
            shape,
            look,
        } = parts;
        let whole = memo(move || {
            items.with(|items| {
                let whole = Whole::new(items.iter().map(|item| {
                    let (name, amount) = part(item);
                    (name, amount, color.as_ref().map(|color| color(item)))
                }));
                Rc::new(if shape == Shape::BarList {
                    whole
                } else {
                    whole.with_the_small_ones_together()
                })
            })
        });
        let is_for_taps = look.selected.is_some();
        let item = look.selected.unwrap_or_else(|| signal(None));
        let write = look.write.unwrap_or_else(|| Box::new(written_plainly));
        let view = PartsView {
            whole,
            item,
            write: write.into(),
            is_for_taps,
        };
        match shape {
            Shape::Donut => donut::view(&view, look.middle),
            Shape::ShareBar => share_bar::view(&view),
            Shape::BarList => bar_list::view(&view),
        }
    }
}
