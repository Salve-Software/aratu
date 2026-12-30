//! A bill of several pages, as a server would send one.

use aratu::components::{list_row, page};
use aratu::pdf::{Document, pdf};
use aratu::{Element, Stack, signal, spawn, text};

use crate::{Message, Screen};

const BILL: &[u8] = include_bytes!("../assets/bill.pdf");

pub(crate) fn row_of_bill(message: Message, screens: Stack<Screen>) -> Element {
    let row = list_row("Read the bill").subtitle("A PDF of three pages");
    let row = row.chevron().on_tap(move || {
        spawn(async move {
            match Document::open(BILL).await {
                Ok(bill) => screens.push(Screen::Bill(bill)),
                Err(error) => message.set(Some(error.to_string())),
            }
        });
    });
    row.into()
}

pub(crate) fn bill(document: &Document) -> Element {
    let (shown, count) = (signal(0), document.pages());
    let number = text(move || format!("{} of {count}", shown.get() + 1));
    let go_on = move || shown.set((shown.get() + 1) % count);
    let number = number.padding(8.0).on_tap(go_on);
    page("Bill")
        .trailing(number)
        .filled_by(pdf(document).page(shown))
        .into()
}
