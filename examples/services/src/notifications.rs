//! Notifications, now, later and each morning.

use std::time::Duration;

use aratu::components::list_row;
use aratu::notifications::{Notification, cancel, permission, request_permission};
use aratu::{Element, Time};

use crate::permission::permission_row;
use crate::{Message, section};

const TIDE: &str = "tide";
const SEVEN: Time = Time::new(7, 0).expect("a time of the day");

pub(crate) fn section_with(message: Message) -> Element {
    let tide = || {
        Notification::new("High tide")
            .body("The water covers the roots of the mangrove at 21:40.")
            .link("aratu-services://tide")
            .id(TIDE)
    };
    let notify = move |show: fn(Notification), told: &str| {
        if permission().is_granted() {
            show(tide());
            message.set(Some(told.into()));
        } else {
            message.set(Some("Notifications are not allowed".into()));
        }
    };
    let soon = |tide: Notification| tide.show_after(Duration::from_secs(5));
    let each_morning = |tide: Notification| tide.show_every(0..7, SEVEN);
    let rows = [
        list_row("Notify now").on_tap(move || notify(Notification::show, "Notified")),
        list_row("Notify in 5 seconds").on_tap(move || notify(soon, "You can close the app")),
        list_row("Notify each day at 7:00")
            .on_tap(move || notify(each_morning, "Until you cancel it")),
        list_row("Cancel it").on_tap(|| cancel(TIDE)),
    ];
    let allow = permission_row("Show notifications", permission, request_permission);
    let rows = std::iter::once(allow).chain(rows.map(Element::from));
    section("Notifications", rows)
}
