use super::{center_of, in_light_and_dark, open, save};

#[test]
fn one_question_is_open_at_a_time() {
    let mut app = open("Questions");
    app.tap("What does it eat?");
    app.settle();
    assert!(app.find("The leaves of the mangrove").is_some());
    app.tap("Does it pinch?");
    app.settle();
    assert!(app.find("The leaves of the mangrove").is_none());
    assert!(app.find("It would rather run.").is_some());
    app.tap("Does it pinch?");
    app.settle();
    assert!(app.find("It would rather run.").is_none());
}

#[test]
fn what_is_below_makes_room_little_by_little() {
    let mut app = open("Questions");
    let place = |app: &aratu::Headless| center_of(app, "Does it pinch?")[1];
    let before = place(&app);
    app.tap("What does it eat?");
    app.advance(0.05);
    let on_its_way = place(&app);
    app.settle();
    assert!(before < on_its_way && on_its_way < place(&app));
}

#[test]
fn pictures() {
    in_light_and_dark("Questions", |app, look| {
        app.tap("Why does it climb?");
        app.advance(0.08);
        save(app, &format!("questions-opening-{look}"));
        app.settle();
        save(app, &format!("questions-{look}"));
    });
}
