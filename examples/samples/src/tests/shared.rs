use super::{center_of, in_light_and_dark, open, save};

#[test]
fn a_picture_opens_a_screen_and_goes_back() {
    let mut app = open("Shared");
    let before = center_of(&app, "Storm");
    app.tap("Storm");
    app.settle();
    assert!(app.find("Seen from the pier.").is_some());
    app.tap("Back");
    app.settle();
    assert_eq!(center_of(&app, "Storm"), before);
}

#[test]
fn pictures() {
    in_light_and_dark("Shared", |app, look| {
        save(app, &format!("shared-{look}"));
        app.tap("Storm");
        app.advance(0.12);
        save(app, &format!("shared-growing-{look}"));
        app.settle();
        save(app, &format!("shared-open-{look}"));
    });
}
