use aratu::prelude::*;

use super::run;

#[test]
fn taps_are_counted_and_kept() {
    let mut app = Headless::launch(run);
    app.tap("Tap me");
    app.tap("Tap me");
    app.relaunch(run);
    assert!(app.find("Tapped 2 times").is_some());
}

// Uses the app by itself, and says what is wrong and where.
#[test]
fn explorer() {
    explorer::explore(run);
}

// Look at what it writes in `target/pictures`: it is what a phone shows.
#[test]
fn pictures() {
    let mut app = Headless::launch(run);
    for (appearance, name) in [(Appearance::Light, "light"), (Appearance::Dark, "dark")] {
        app.set_appearance(appearance);
        let file = format!("target/pictures/{name}.png");
        app.save_picture(file).expect("a picture");
    }
}
