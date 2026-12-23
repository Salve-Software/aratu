//! Notifications, now and later.

use std::time::Duration;

use aratu::Element;
use aratu::components::list_row;
use aratu::notifications::{Notification, cancel, permission, request_permission};

use crate::permission::permission_row;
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
        list_row("Notify now").on_tap(move || tide().show()),
        list_row("Notify in 5 seconds").on_tap(move || {
            tide().show_after(Duration::from_secs(5));
            message.set(Some("You can close the app".into()));
        }),
        list_row("Cancel it").on_tap(|| cancel(TIDE)),
    ];
    let allow = permission_row("Show notifications", permission, request_permission);
    let rows = std::iter::once(allow).chain(rows.map(Element::from));
    section("Notifications", rows)
}
