use aratu::prelude::*;

use super::{in_light_and_dark, open, save};

fn value(app: &Headless) -> String {
    app.find("Signature").expect("the pad").value
}

fn sign(app: &mut Headless) {
    let [left, top, ..] = app.find("Signature").expect("the pad").frame;
    app.press([left + 40.0, top + 140.0]);
    for (x, y) in [
        (90.0, 40.0),
        (110.0, 160.0),
        (150.0, 90.0),
        (180.0, 150.0),
        (300.0, 100.0),
    ] {
        app.move_finger([left + x, top + y], 0.15);
    }
    app.lift();
}

#[test]
fn each_time_that_a_finger_goes_down_is_a_line_that_can_be_undone() {
    let mut app = open("Ink");
    sign(&mut app);
    let [x, y, ..] = app.find("Signature").expect("the pad").frame;
    app.tap_at(x + 200.0, y + 60.0);
    assert_eq!(value(&app), "2 lines");
    app.tap("Undo");
    assert_eq!(value(&app), "1 lines");
    app.tap("Undo");
    assert!(app.find("Undo").expect("the button").state.disabled);
}

#[test]
fn a_tap_leaves_a_dot() {
    let mut app = open("Ink");
    let [x, y, ..] = app.find("Signature").expect("the pad").frame;
    let before = app.picture();
    app.tap_at(x + 200.0, y + 60.0);
    assert_ne!(app.picture(), before);
}

#[test]
fn two_fingers_draw_two_lines() {
    let mut app = open("Ink");
    let [x, y, width, height] = app.find("Signature").expect("the pad").frame;
    app.pinch([x + width / 2.0, y + height / 2.0], [60.0, 260.0], 0.0, 0.4);
    assert_eq!(value(&app), "2 lines");
}

#[test]
fn pictures() {
    in_light_and_dark("Ink", |app, look| {
        sign(app);
        let [x, y, ..] = app.find("Signature").expect("the pad").frame;
        app.tap_at(x + 200.0, y + 60.0);
        app.settle();
        save(app, &format!("ink-{look}"));
    });
}
