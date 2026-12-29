use aratu::system::opened;

use super::{in_light_and_dark, open, save};

#[test]
fn a_tap_on_a_pin_goes_there_and_tells_more() {
    let mut app = open("Places");
    app.settle();
    app.tap("Rock pools");
    app.settle();
    app.tap("Show the way");
    let asked = opened();
    assert!(asked[0].ends_with("9.988,-29.962"), "{asked:?}");
}

#[test]
fn pictures() {
    in_light_and_dark("Places", |app, look| {
        app.settle();
        save(app, &format!("places-{look}"));
        app.tap("Lighthouse");
        app.settle();
        save(app, &format!("places-chosen-{look}"));
    });
}
