use aratu::prelude::*;

pub(crate) fn sample() -> Element {
    let (pages, price) = (signal(None), signal(9.9));
    let (form, saved) = (form(), signal(None));
    let save = move || {
        if form.check() {
            let pages = pages.get().unwrap_or_default();
            saved.set(Some(format!("Saved a book of {pages} pages")));
        }
    };
    column()
        .gap(16.0)
        .child(
            number_field(pages, 1..=9_999)
                .label("Pages")
                .placeholder("320")
                .required(form),
        )
        .child(number_field(price, 0.0..=500.0).label("Price").decimals(2))
        .child(button("Save").on_tap(save))
        .child(caption(saved))
}
