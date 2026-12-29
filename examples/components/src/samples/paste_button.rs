use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let code = signal(String::new());
    column()
        .gap(12.0)
        .child(text_field(code).label("Code").keyboard(Keyboard::Number))
        .child(paste_button(move |text| code.set(text)))
}
