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
    let notify_after = move |delay, told: &str| {
        if permission().is_granted() {
            tide().show_after(delay);
            message.set(Some(told.into()));
        } else {
            message.set(Some("Notifications are not allowed".into()));
        }
    };
    let rows = [
        list_row("Notify now").on_tap(move || notify_after(Duration::ZERO, "Notified")),
        list_row("Notify in 5 seconds")
            .on_tap(move || notify_after(Duration::from_secs(5), "You can close the app")),
        list_row("Cancel it").on_tap(|| cancel(TIDE)),
    ];
    let allow = permission_row("Show notifications", permission, request_permission);
    let rows = std::iter::once(allow).chain(rows.map(Element::from));
    section("Notifications", rows)
}
