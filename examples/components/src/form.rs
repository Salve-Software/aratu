//! A form that checks what is written.

use aratu::components::{body, button, card, checkbox, nav_bar, text_field};
use aratu::{Element, Keyboard, column, saved, signal};

use crate::{Message, page};

const MIN_PASSWORD: usize = 8;

pub(crate) fn screen(message: Message) -> Element {
    let (name, email) = (saved("name", String::new()), saved("email", String::new()));
    let (password, accepts) = (signal(String::new()), signal(false));
    let is_email = move || email.with(|email| email.contains('@') && email.contains('.'));
    let is_long = move || password.with(|password| password.chars().count() >= MIN_PASSWORD);
    let is_valid =
        move || name.with(|name| !name.is_empty()) && is_email() && is_long() && accepts.get();

    let email_error = move || {
        let is_wrong = email.with(|email| !email.is_empty()) && !is_email();
        is_wrong.then(|| "Write an email like ana@example.com".to_owned())
    };
    let password_error = move || {
        let is_short = password.with(|password| !password.is_empty()) && !is_long();
        is_short.then(|| format!("At least {MIN_PASSWORD} characters"))
    };
    let fields = card()
        .gap(16.0)
        .child(body(
            "Create an account to keep your notes on every device.",
        ))
        .child(text_field(name).label("Name").placeholder("Ana Ribeiro"))
        .child(
            text_field(email)
                .label("Email")
                .placeholder("ana@example.com")
                .keyboard(Keyboard::Email)
                .error(email_error),
        )
        .child(
            text_field(password)
                .label("Password")
                .secure()
                .error(password_error),
        )
        .child(checkbox("I accept the terms", accepts))
        .child(
            button("Create account")
                .disabled(move || !is_valid())
                .on_tap(move || message.set(Some(format!("Welcome, {}", name.get())))),
        );
    page(nav_bar("New account"), column().child(fields))
}
