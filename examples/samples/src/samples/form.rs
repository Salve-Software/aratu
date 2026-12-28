//! A form that says beside each field what is wrong with it, once that was left or is to be saved. There is a link
//! in the text under it.

use aratu::prelude::*;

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
        .child(rich(about_rules).color(theme::muted_text))
        .child(toast(message))
        .footer(button("Save").on_tap(save))
        .into()
}

fn about_rules() -> Vec<Span> {
    let rules = span("the rules").color(theme::accent());
    let rules = rules.on_tap(|| aratu::system::open_url("https://example.com/rules"));
    vec![span("Everybody sees it. See "), rules, span(".")]
}
