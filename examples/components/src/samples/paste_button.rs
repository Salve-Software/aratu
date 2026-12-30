use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let code = signal(String::new());
    let field = text_field(code).label("Code").keyboard(Keyboard::Number);
    let beside = paste_button(move |text| code.set(text)).icon_only();
    let line = row().gap(8.0).align(Align::End);
    column()
        .gap(12.0)
        .child(line.child(column().flex(1.0).child(field)).child(beside))
        .child(paste_button(move |text| code.set(text)))
}
