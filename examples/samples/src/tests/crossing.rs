use super::{in_light_and_dark, open, save};

#[test]
fn the_boat_rocks_until_the_photos_are_there() {
    let mut app = open("Crossing");
    app.settle();
    assert!(!app.needs_frames(), "the boat waits");
    app.tap("Send");
    app.advance(1.0);
    assert!(app.find("On the way…").is_some());
    assert!(!app.needs_frames(), "the compositor moves the boat");
    app.advance(1.2);
    assert!(app.find("All of them are there").is_some());
    assert!(app.find("Sent").is_some(), "the check mark has a name");
    app.settle();
    assert!(!app.needs_frames());
    app.tap("Send them again");
    app.advance(0.5);
    assert!(app.find("Sent").is_none());
}

#[test]
fn pictures() {
    in_light_and_dark("Crossing", |app, look| {
        app.settle();
        app.tap("Send");
        app.advance(0.5);
        save(app, &format!("crossing-{look}"));
        app.advance(2.0);
        save(app, &format!("crossing-sent-{look}"));
    });
}
