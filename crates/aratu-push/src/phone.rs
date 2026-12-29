//! What the phone tells: where a server reaches the app, and what has come from there.

use std::cell::RefCell;
use std::rc::Rc;

use aratu_ui::{
    Headless, Signal, listen_outside_as, on_cleanup, on_test_phone, signal, unowned, untrack,
};
use serde::{Deserialize, Serialize};

use crate::session::WRITTEN;
use crate::{Message, Token, platform};

type Handler = Rc<RefCell<dyn FnMut(&Message) -> bool>>;

// The platform waits for an answer to a message, by its number.
#[derive(Serialize, Deserialize)]
pub(crate) enum Told {
    Token(Token),
    Message(u64, Message),
}

#[derive(Default)]
struct Phone {
    token: Option<Signal<Option<Token>>>,
    is_asked_for_token: bool,
    last_id: u64,
    handlers: Vec<(u64, Handler)>,
}

thread_local! {
    static PHONE: RefCell<Phone> = RefCell::default();
}

fn with_phone<R>(f: impl FnOnce(&mut Phone) -> R) -> R {
    if Headless::is_running() {
        on_test_phone(f)
    } else {
        PHONE.with_borrow_mut(f)
    }
}

pub(crate) fn known_token() -> Signal<Option<Token>> {
    if let Some(known) = with_phone(|phone| phone.token) {
        return known;
    }
    let token = unowned(|| signal(None));
    with_phone(|phone| phone.token = Some(token));
    if !Headless::is_asked()
        && let Some(teller) = unowned(|| listen_outside_as("push", WRITTEN, hear))
    {
        platform::tell(teller);
    }
    token
}

/// Returns where the server of the app sends to reach it on this phone, once the system has told it. The first
/// call asks for it. It is a signal: give it to the server in an effect, as it changes at times.
pub fn token() -> Option<Token> {
    let token = known_token();
    let is_asked = with_phone(|phone| std::mem::replace(&mut phone.is_asked_for_token, true));
    if !is_asked && !Headless::is_running() {
        platform::register();
    }
    token.get()
}

/// Calls `handler` with each message that comes while the app is open, until its scope ends. The user sees the
/// notification if it returns `true`, and always if the app is out of sight.
pub fn on_message(handler: impl FnMut(&Message) -> bool + 'static) {
    known_token();
    let handler: Handler = Rc::new(RefCell::new(handler));
    let id = with_phone(|phone| {
        phone.last_id += 1;
        phone.handlers.push((phone.last_id, handler));
        phone.last_id
    });
    on_cleanup(move || with_phone(|phone| phone.handlers.retain(|(at, _)| *at != id)));
}

fn hear(told: Told) {
    match told {
        Told::Token(token) => known_token().set(Some(token)),
        Told::Message(number, message) => {
            let is_shown = ask_the_app(&message);
            platform::answer(number, message, is_shown);
        }
    }
}

// Each of them hears of it, and one that says no is enough.
pub(crate) fn ask_the_app(message: &Message) -> bool {
    let handlers = with_phone(|phone| phone.handlers.clone());
    let answers = handlers.iter().rev().map(|(_, handler)| {
        let mut handler = handler.borrow_mut();
        untrack(|| handler(message))
    });
    answers.fold(true, |is_shown, answer| is_shown & answer)
}
