//! An album used as with a finger: its months stay at the top, and its photos make room for a new one.

use super::*;

fn frame(app: &Headless, label: &str) -> [f32; 4] {
    app.find(label).expect(label).frame
}

#[test]
fn photos_are_side_by_side_under_their_month() {
    let mut app = open("Album");
    let [month, first, second] = [
        "January 2026",
        "Thursday, January 15",
        "Tuesday, January 13",
    ]
    .map(|it| frame(&app, it));
    assert!(month[1] < first[1], "the month is over its photos");
    assert_eq!(first[1], second[1], "they share a line");
    let gap = second[0] - first[0] - first[2];
    assert!((gap - 3.0).abs() < 0.01, "{gap} points between them");
    assert!((first[2] - first[3]).abs() < 0.01, "they are squares");

    let top = month[1];
    app.scroll_to("Sunday, November 30");
    app.settle();
    assert!(app.find("January 2026").is_none());
    assert!((frame(&app, "December 2025")[1] - top).abs() < 0.01);
}

#[test]
fn a_photo_that_is_taken_comes_first_and_the_others_go_on_by_one() {
    let mut app = open("Album");
    let place = |app: &Headless| frame(app, "Tuesday, January 13");
    let (second, third) = (place(&app), frame(&app, "Sunday, January 11"));
    app.tap("Take a photo");
    app.settle();
    let new = app.elements().into_iter();
    let new = new.filter(|it| it.label == "Thursday, January 15").count();
    assert_eq!(new, 2);
    assert_ne!(place(&app), second);
    assert_eq!(place(&app)[..2], third[..2]);
}

#[test]
fn pictures() {
    in_light_and_dark("Album", |app, look| {
        save(app, &format!("album-{look}"));
        app.scroll_to("Monday, November 24");
        app.settle();
        save(app, &format!("album-scrolled-{look}"));
    });
}
