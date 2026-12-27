//! Rows that are held and dragged to another place, or swiped away, and stay so on the disk.

use aratu::prelude::*;
use serde::{Deserialize, Serialize};

const CLOSING: Spring = Spring::new(3.0, 1.0);

#[derive(Clone, PartialEq, Serialize, Deserialize)]
struct Boat {
    id: usize,
    name: String,
}

pub(crate) fn sample() -> Element {
    let names = ["Albatross", "Barnacle", "Curlew", "Dipper", "Egret"].map(String::from);
    let first = names.into_iter().enumerate();
    let first = first.map(|(id, name)| Boat { id, name });
    let boats = persisted("boats", first.collect::<Vec<_>>());
    let rows = list_of(boats, |boat| boat.id, move |boat| boat_row(boats, boat))
        .reorderable(move |from, to| boats.move_item(from, to));
    page("Boats").filled_by(rows).into()
}

fn boat_row(boats: Signal<Vec<Boat>>, boat: Signal<Boat>) -> Element {
    let remove = move || boats.retain(|other| other.id != boat.get().id);
    let grip = icon(icons::GRIP).color(theme::muted_text);
    let handle = row().padding(10.0).child(grip).reorder_handle();
    let row = swipeable(list_row(move || boat.get().name).trailing(handle))
        .trailing(swipe_action("Delete", remove).destructive());
    Element::from(row).folding(CLOSING)
}
