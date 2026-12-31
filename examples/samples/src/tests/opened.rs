//! What the tests of the samples share. In an app, `run` is in the place of `run_one`.

use aratu::prelude::*;

use crate::samples::SAMPLES;

pub(super) fn run_one(name: &str) -> Result<(), aratu::Error> {
    let sample = SAMPLES.into_iter().find(|sample| sample.name == name);
    let sample = sample.expect("a sample");
    aratu::run(Theme::default().config(), sample.build)
}

pub(super) fn open(name: &str) -> Headless {
    Headless::launch(|| run_one(name))
}

// Look at what it writes in `target/pictures`: it is what a phone shows.
pub(super) fn in_light_and_dark(name: &str, show: impl Fn(&mut Headless, &str)) {
    for (appearance, look) in [(Appearance::Light, "light"), (Appearance::Dark, "dark")] {
        let mut app = open(name);
        app.set_appearance(appearance);
        show(&mut app, look);
    }
}

pub(super) fn save(app: &mut Headless, name: &str) {
    let file = format!("target/pictures/{name}.png");
    app.save_picture(file).expect("a picture");
}
