use aratu::prelude::*;

use super::{in_light_and_dark, open, save};

fn rating(app: &Headless) -> String {
    app.find("Rating").expect("the stars").value
}

#[test]
fn a_finger_sets_the_stars_with_a_tap_or_a_drag() {
    let mut app = open("Stars");
    let [x, y, width, height] = app.find("Rating").expect("the stars").frame;
    let middle = y + height / 2.0;
    app.tap_at(x + 10.0, middle);
    assert_eq!(rating(&app), "1 of 5");
    app.press([x + 10.0, middle]);
    app.move_finger([x + width + 30.0, middle], 0.2);
    app.lift();
    assert_eq!(rating(&app), "5 of 5");
}

#[test]
fn a_screen_reader_knows_that_it_can_change() {
    let app = open("Stars");
    assert!(app.find("Rating").expect("the stars").state.adjustable);
}

#[test]
fn pictures() {
    in_light_and_dark("Stars", |app, look| save(app, &format!("stars-{look}")));
}
