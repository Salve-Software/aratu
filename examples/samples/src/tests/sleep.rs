use super::{center_of, in_light_and_dark, open, save};

#[test]
fn a_night_that_is_read_is_in_the_title() {
    let mut app = open("Sleep");
    app.settle();
    assert!(app.find("On average").is_some());
    let [x, y] = center_of(&app, "Deep, Dreams, Light");
    app.tap_at(x, y);
    assert!(app.find("Thursday, March 5").is_some(), "{:?}", app.read());
    assert!(app.find("5 h").is_some());
}

#[test]
fn pictures() {
    in_light_and_dark("Sleep", |app, look| {
        app.settle();
        let [x, y] = center_of(app, "Deep, Dreams, Light");
        app.tap_at(x, y);
        app.settle();
        save(app, &format!("sleep-{look}"));
    });
}
