//! A number that only the owner of the phone sees.

use aratu::biometrics::{self, Error, Method, authenticate};
use aratu::components::list_row;
use aratu::{AppState, Element, app_state, effect, signal, spawn};

use crate::{Message, section};

pub(crate) fn safe(message: Message) -> Element {
    let is_open = signal(false);
    effect(move || {
        if app_state() == AppState::Hidden {
            is_open.set(false);
        }
    });
    let show = move || {
        spawn(async move {
            match authenticate("See the number of the safe").await {
                Ok(()) => is_open.set(true),
                Err(Error::Canceled) => {}
                Err(error) => message.set(Some(error.to_string())),
            }
        });
    };
    let number = list_row("Number of the safe")
        .subtitle(asked_for)
        .value(move || if is_open.get() { "2580" } else { "Show" })
        .on_tap(show);
    section("The owner", [number.into()])
}

fn asked_for() -> &'static str {
    match biometrics::method() {
        Method::Unknown => "",
        Method::Nothing => "This phone lets anybody in",
        Method::Code => "Asks for the code of the phone",
        Method::Face => "Asks for your face",
        Method::Finger => "Asks for your finger",
        Method::FaceOrFinger => "Asks for your face or finger",
    }
}
