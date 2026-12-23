//! Notifications, now and later.

use std::time::Duration;

use aratu::components::list_row;
use aratu::notifications::{Notification, cancel, request_permission};
use aratu::{Element, spawn};

use crate::{Message, section};

const TIDE: &str = "tide";

pub(crate) fn section_with(message: Message) -> Element {
    let tide = || {
        Notification::new("High tide")
            .body("The water covers the roots of the mangrove at 21:40.")
            .link("aratu-services://tide")
            .id(TIDE)
    };
    let rows = [
        list_row("Allow notifications").on_tap(move || {
            spawn(async move {
                let is_allowed = request_permission().await;
                let answer = if is_allowed { "Allowed" } else { "Not allowed" };
                message.set(Some(answer.into()));
            });
        }),
        list_row("Notify now").on_tap(move || tide().show()),
        list_row("Notify in 5 seconds").on_tap(move || {
            tide().show_after(Duration::from_secs(5));
            message.set(Some("You can close the app".into()));
        }),
        list_row("Cancel it").on_tap(|| cancel(TIDE)),
    ];
    section("Notifications", rows.map(Element::from))
}
