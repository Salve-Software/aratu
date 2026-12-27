use super::{in_light_and_dark, open, save};

#[test]
fn what_is_typed_is_found_after_a_pause() {
    let mut app = open("Search");
    app.advance(0.2);
    app.settle();
    assert!(app.find("20000 boats").is_some());
    app.tap("Find a boat");
    app.type_text("curlew 1000");
    app.advance(0.1);
    assert!(app.find("20000 boats").is_some(), "no pause yet");
    app.advance(0.2);
    app.settle();
    assert!(app.find("Curlew 10002").is_some());
}

#[test]
fn pictures() {
    in_light_and_dark("Search", |app, look| {
        app.tap("Find a boat");
        app.type_text("heron 77");
        app.advance(0.2);
        app.settle();
        save(app, &format!("search-{look}"));
    });
}
