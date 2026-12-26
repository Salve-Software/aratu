use aratu::prelude::*;

use super::{center_of, in_light_and_dark, open, save};

fn left_of(app: &Headless, label: &str) -> f32 {
    center_of(app, label)[0]
}

#[test]
fn a_card_that_is_thrown_leaves_the_pile() {
    let mut app = open("Cards");
    let [x, y] = center_of(&app, "Albatross");
    app.drag([x, y], [x + 120.0, y], 0.1);
    app.settle();
    assert!(app.find("Albatross").is_none());
    assert!(app.find("4 to go").is_some());
    let [x, y] = center_of(&app, "Barnacle");
    app.drag([x, y], [x - 180.0, y], 1.0);
    app.settle();
    assert!(app.find("3 to go").is_some(), "far enough, though slow");
}

#[test]
fn a_card_that_is_let_go_springs_back() {
    let mut app = open("Cards");
    let [x, y] = center_of(&app, "Albatross");
    app.drag([x, y], [x + 60.0, y], 1.0);
    app.settle();
    assert_eq!(center_of(&app, "Albatross"), [x, y]);
}

#[test]
fn a_card_that_is_caught_on_its_way_back_does_not_jump() {
    let mut app = open("Cards");
    let [x, y] = center_of(&app, "Albatross");
    app.press([x, y]);
    app.move_finger([x + 130.0, y], 1.5);
    app.advance(0.2);
    app.lift();
    app.advance(0.05);
    let at = left_of(&app, "Albatross");
    assert!(at > x + 40.0, "still on its way: {at}");
    app.press([at, y]);
    let mut last = at;
    for step in 1..=12 {
        app.move_finger([at + 2.0 * step as f32, y], 0.01);
        let now = left_of(&app, "Albatross");
        assert!((now - last).abs() < 25.0, "from {last} to {now}");
        last = now;
    }
}

#[test]
fn a_card_that_is_caught_as_it_leaves_stays() {
    let mut app = open("Cards");
    let [x, y] = center_of(&app, "Albatross");
    app.drag([x, y], [x + 100.0, y], 0.1);
    app.advance(0.03);
    let at = left_of(&app, "Albatross");
    app.press([at.min(380.0), y]);
    app.move_finger([at.min(380.0) - 150.0, y], 0.5);
    app.lift();
    app.settle();
    assert_eq!(center_of(&app, "Albatross"), [x, y]);
    assert!(app.find("5 to go").is_some());
}

#[test]
fn a_screen_reader_answers_by_name() {
    let mut app = open("Cards");
    for card in ["Albatross", "Barnacle", "Curlew", "Dipper", "Egret"] {
        app.act(card, "Yes");
        app.settle();
    }
    assert!(app.find("0 to go").is_some());
}

#[test]
fn pictures() {
    in_light_and_dark("Cards", |app, look| {
        save(app, &format!("cards-{look}"));
        let [x, y] = center_of(app, "Albatross");
        app.press([x, y]);
        app.move_finger([x + 110.0, y], 0.3);
        save(app, &format!("cards-dragged-{look}"));
    });
}
