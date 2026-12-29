//! The phone of a test, which gets what the test sends.

use aratu_ui::{AppState, app_state, untrack};

use crate::phone::{ask_the_app, is_for_nobody_open, known_token, wake};
use crate::{Message, Token};

/// Sets what `token` returns in a headless app, for tests. It is `None` at first.
pub fn set_token(token: Option<Token>) {
    known_token().set(token);
}

/// Sends a message to a headless app, as its server does, for tests. What the user sees of it is in
/// `notified()`, of `notifications`, if they allowed that.
pub fn receive(message: Message) {
    if is_for_nobody_open(&message) {
        return wake(message.data, || ());
    }
    let is_away = untrack(app_state) == AppState::Hidden;
    let is_shown_by_the_phone = is_away && !message.is_only_for_the_app();
    if is_shown_by_the_phone || ask_the_app(&message) {
        message.show();
    }
}
