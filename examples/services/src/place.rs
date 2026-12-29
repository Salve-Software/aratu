//! Where the phone is, once, and how far it goes.

use aratu::components::list_row;
use aratu::location::{Accuracy, Position, find, follow, permission, request_permission};
use aratu::{Element, effect, show, signal, spawn};

use crate::permission::permission_row;
use crate::{Message, section};

pub(crate) fn place(message: Message) -> Element {
    let is_followed = signal(false);
    let look = list_row("Where am I?").on_tap(move || {
        spawn(async move {
            let told = match find(Accuracy::Rough).await {
                Ok(here) => told_of(&here),
                Err(error) => error.to_string(),
            };
            message.set(Some(told));
        });
    });
    let rows = [
        permission_row("Use the place", permission, request_permission),
        look.into(),
        list_row("Follow the phone").switch(is_followed).into(),
        show(is_followed, way_from_here),
    ];
    section("The place", rows)
}

fn told_of(here: &Position) -> String {
    let (north, east) = (here.place.latitude, here.place.longitude);
    format!("At {north:.4}, {east:.4}, to {:.0} meters", here.accuracy)
}

fn way_from_here() -> Element {
    let here = follow(Accuracy::Exact);
    let start = signal(None);
    effect(move || {
        if let (Ok(here), None) = (here.get(), start.get_untracked()) {
            start.set(Some(here.place));
        }
    });
    let told = move || match here.get() {
        Ok(here) => {
            let start = start.get().unwrap_or(here.place);
            format!("{:.0} meters away", here.place.distance_to(start))
        }
        Err(error) => error.to_string(),
    };
    list_row(told).into()
}
