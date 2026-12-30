//! Somebody that the user chooses among their contacts, and a visit for their calendar.

use std::time::Duration;

use aratu::components::list_row;
use aratu::system::{Appointment, Contact, pick_contact, pick_contacts};
use aratu::{Date, Element, Moment, Time, resumable, spawn};

use crate::{Message, section};

const NINE: Time = Time::new(9, 0).expect("a time");

pub(crate) fn people(message: Message) -> Element {
    let choose = resumable("contact", move || async move {
        if let Some(contact) = pick_contact().await {
            message.set(Some(told(&contact)));
        }
    });
    let one = list_row("Choose a contact").subtitle("No permission is asked for");
    let one = one.chevron().on_tap(move || choose.start());
    let several = list_row("Choose the crew").chevron().on_tap(move || {
        spawn(async move {
            let crew = pick_contacts().await;
            if !crew.is_empty() {
                let names = crew.into_iter().map(|contact| contact.name);
                message.set(Some(names.collect::<Vec<_>>().join(", ")));
            }
        });
    });
    let visit = list_row("Plan a visit").subtitle("Tomorrow at nine");
    let visit = visit.chevron().on_tap(move || {
        spawn(async move {
            let is_kept = visit_of_tomorrow().add().await;
            let told = if is_kept {
                "In your calendar"
            } else {
                "Not in your calendar"
            };
            message.set(Some(told.into()));
        });
    });
    section("People and days", [one, several, visit].map(Element::from))
}

pub(crate) fn visit_of_tomorrow() -> Appointment {
    let begins = Moment::at(Date::today().add_days(1), NINE);
    Appointment::new(
        "Visit to the harbor",
        begins,
        begins + Duration::from_hours(1),
    )
    .place("Pier 3, Florianópolis")
    .notes("Bring the charts")
}

fn told(contact: &Contact) -> String {
    let reached = contact.phones.iter().chain(&contact.emails);
    let parts = std::iter::once(&contact.name).chain(reached);
    parts.cloned().collect::<Vec<_>>().join(", ")
}
