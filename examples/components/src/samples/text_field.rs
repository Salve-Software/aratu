use aratu::components::text_field;
use aratu::{Element, Keyboard, column, signal};

pub(crate) fn sample() -> Element {
    let email = signal(String::new());
    let password = signal(String::new());
    let is_wrong = move || email.with(|email| !email.is_empty() && !email.contains('@'));
    column()
        .gap(16.0)
        .child(
            text_field(email)
                .label("Email")
                .placeholder("ana@example.com")
                .keyboard(Keyboard::Email)
                .error(move || is_wrong().then(|| "An email has an @".into())),
        )
        .child(text_field(password).label("Password").secure())
}
