//! What is left to buy, on the home screen of the phone.

use aratu::prelude::*;
use aratu::widgets::{self, Place, Size, link};

use crate::store::{self, Item};
use crate::{item, words};

const ITEMS: &str = "items";

pub(crate) fn keep_up_to_date() {
    effect(|| widgets::put(ITEMS, &store::items().get()));
}

pub(crate) fn to_buy(place: &mut Place) -> Element {
    let mut items: Vec<Item> = widgets::get(ITEMS).unwrap_or_default();
    items.retain(|item| !item.is_bought);
    let rows = if place.size() == Size::Large { 9 } else { 3 };
    let row = |item: &Item| {
        let title = body(item::title_of(item)).max_lines(1);
        link(format!("shopping://item/{}", item.id), title)
    };
    column()
        .padding(16.0)
        .gap(8.0)
        .child(heading(words::to_buy(items.len())))
        .children(items.iter().take(rows).map(row))
}
