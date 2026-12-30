//! Codes that another phone reads, and those in a photo.

use std::path::Path;

use aratu::codes::{Code, CodeKind, bar_code, qr_code, read_codes};
use aratu::components::list_row;
use aratu::images::{Size, decode};
use aratu::system::pick_photos;
use aratu::{Element, background, column, resumable, row};

use crate::{Message, section};

pub(crate) const VISIT: &str = "aratu-services://visit/7";
pub(crate) const KINDS: [CodeKind; 5] = [
    CodeKind::Qr,
    CodeKind::Ean13,
    CodeKind::Ean8,
    CodeKind::Code128,
    CodeKind::Itf,
];

pub(crate) fn codes(message: Message) -> Element {
    let read = resumable("codes", move || async move {
        if let Some(photo) = pick_photos(1).await.pop() {
            let codes = background(move || codes_in(&photo)).await;
            let texts: Vec<String> = codes.into_iter().map(|code| code.text).collect();
            let has_none = texts.is_empty();
            message.set(Some(if has_none {
                "No code is in it".into()
            } else {
                texts.join(", ")
            }));
        }
    });
    let row_to_read = list_row("Read the codes in a photo").chevron();
    let row_to_read = row_to_read.on_tap(move || read.start());
    let visit = qr_code(VISIT).width(150.0).radius(8.0);
    let book = bar_code(CodeKind::Ean13, "9780306406157")
        .size(170.0, 90.0)
        .radius(8.0);
    let shown = row()
        .center()
        .gap(16.0)
        .padding(16.0)
        .child(visit.accessibility_label("The code of the visit"))
        .child(book.accessibility_label("The code of the book"));
    section("Codes", [row_to_read.into(), column().child(shown)])
}

fn codes_in(photo: &Path) -> Vec<Code> {
    let file = std::fs::read(photo).unwrap_or_default();
    let photo = decode(&file, Size::Within(2_000, 2_000));
    photo.map_or_else(|_| Vec::new(), |photo| read_codes(&photo, &KINDS))
}
