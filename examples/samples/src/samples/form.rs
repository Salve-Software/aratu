//! A form that says beside each field what is wrong with it, once that was left or is to be saved.

use aratu::components::{button, form, page, text_field, toast};
use aratu::{Element, Keyboard, hide_keyboard, signal};

pub(crate) fn sample() -> Element {
    let (title, pages) = (signal(String::new()), signal(String::new()));
    let (form, message) = (form(), signal(None));
    let save = move || {
        if form.check() {
            hide_keyboard();
            message.set(Some(format!("{} is saved", title.get())));
        }
    };
    let title = text_field(title).label("Title").check(form, |title| {
        title.trim().is_empty().then_some("Every book has a title")
    });
    let pages = text_field(pages)
        .label("Pages")
        .keyboard(Keyboard::Number)
        .check(form, |pages| match pages.parse::<u32>() {
            Ok(1..) => None,
            _ => Some("A number above zero"),
        });
    page("A book")
        .child(title)
        .child(pages)
        .child(toast(message))
        .footer(button("Save").on_tap(save))
        .into()
}
