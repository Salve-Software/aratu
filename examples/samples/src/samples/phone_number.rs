//! A phone number, whose signs come as it is typed, and which the phone may fill in.

use aratu::prelude::*;

const MASK: &str = "(##) #####-####";

pub(crate) fn sample() -> Element {
    let (number, message) = (saved("number", String::new()), signal(None));
    let is_whole = move || number.with(|number| number.len() == 11);
    let save = move || message.set(Some(format!("{} is saved", masked(&number.get(), MASK))));
    page("Who calls?")
        .child(
            masked_field(number, MASK)
                .label("Phone")
                .keyboard(Keyboard::Phone)
                .autofill(Autofill::Phone),
        )
        .child(toast(message))
        .footer(button("Save").disabled(move || !is_whole()).on_tap(save))
        .into()
}
