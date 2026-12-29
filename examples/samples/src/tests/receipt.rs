use std::fs;

use aratu::Image;
use aratu::images::{Size, decode};
use aratu::system::{Permission, Shared, answer_requests_with, saved_photos, shared};

use super::{in_light_and_dark, open, save};

fn picture_in(file: &std::path::Path) -> Image {
    let file = fs::read(file).expect("a file");
    decode(&file, Size::Whole).expect("a picture")
}

#[test]
fn the_receipt_is_shared_as_a_picture() {
    let mut app = open("Receipt");
    app.tap("Share");
    app.settle();
    let [Shared::File(file)] = &shared()[..] else {
        panic!("a picture, not {:?}", shared());
    };
    assert!(file.ends_with("Receipt 2041.png"), "{}", file.display());
    assert_eq!(picture_in(file).width(), 360 * 3);
}

#[test]
fn it_is_among_the_photos_if_the_user_lets_the_app() {
    let mut app = open("Receipt");
    app.tap("Add to photos");
    app.settle();
    assert!(app.find("The app may not add to your photos").is_some());

    answer_requests_with(Permission::Granted);
    let mut app = open("Receipt");
    app.tap("Add to photos");
    app.settle();
    assert!(app.find("It is among your photos").is_some());
    assert_eq!(saved_photos().len(), 1);
}

#[test]
fn pictures() {
    in_light_and_dark("Receipt", |app, look| {
        save(app, &format!("receipt-{look}"));
        app.tap("Share");
        app.settle();
        if let [Shared::File(file)] = &shared()[..] {
            let copy = format!("target/pictures/receipt-shared-{look}.png");
            fs::copy(file, copy).expect("a picture");
        }
    });
}
