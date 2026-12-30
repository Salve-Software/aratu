mod album;
mod board;
mod cards;
mod chart;
mod chat;
mod clips;
mod club;
mod comments;
mod crossing;
mod diary;
mod episode;
mod films;
mod form;
mod header;
mod ink;
mod logbook;
mod phone_number;
mod places;
mod poster;
mod questions;
mod receipt;
mod rows;
mod search;
mod server;
mod shared;
mod sign_in;
mod sleep;
mod spending;
mod stars;
mod trip;
mod wall;
mod weather;

use aratu::biometrics::authenticate_with;
use aratu::explorer::Explorer;
use aratu::prelude::*;

use super::run;
use super::samples::SAMPLES;

const STEPS_FOR_EACH: usize = 300;

fn run_one(name: &str) -> Result<(), aratu::Error> {
    let sample = SAMPLES.into_iter().find(|sample| sample.name == name);
    let sample = sample.expect("a sample");
    aratu::run(Theme::default().config(), sample.build)
}

fn open(name: &str) -> Headless {
    Headless::launch(|| run_one(name))
}

fn center_of(app: &Headless, label: &str) -> [f32; 2] {
    let [x, y, width, height] = app.find(label).expect(label).frame;
    [x + width / 2.0, y + height / 2.0]
}

// Look at what it writes in `target/pictures`: it is what a phone shows.
fn in_light_and_dark(name: &str, show: impl Fn(&mut Headless, &str)) {
    for (appearance, look) in [(Appearance::Light, "light"), (Appearance::Dark, "dark")] {
        let mut app = open(name);
        app.set_appearance(appearance);
        show(&mut app, look);
    }
}

fn save(app: &mut Headless, name: &str) {
    let file = format!("target/pictures/{name}.png");
    app.save_picture(file).expect("a picture");
}

#[test]
fn every_sample_opens_from_the_list_and_leads_back() {
    for sample in SAMPLES {
        let mut app = Headless::launch(run);
        app.tap(sample.name);
        app.settle();
        assert!(app.go_back(), "{} opened", sample.name);
        app.settle();
        assert!(app.find("Samples").is_some(), "{} leads back", sample.name);
    }
}

#[test]
fn every_sample_fits_a_small_phone_with_large_letters() {
    for sample in SAMPLES {
        let mut app = open(sample.name);
        app.set_size(320.0, 568.0);
        app.set_text_scale(1.4);
        app.settle();
        expect_between(&app, sample.name, [0.0, 320.0]);
        save(&mut app, &format!("small/{}", sample.name));
    }
}

#[test]
fn no_sample_is_under_the_notch_of_a_phone_that_is_turned() {
    let notch = 59.0;
    for sample in SAMPLES {
        let mut app = open(sample.name);
        app.set_size(844.0, 390.0);
        app.set_safe_area(Insets::horizontal(notch) + Insets::bottom(21.0));
        app.settle();
        expect_between(&app, sample.name, [notch, 844.0 - notch]);
        save(&mut app, &format!("turned/{}", sample.name));
    }
}

fn expect_between(app: &Headless, name: &str, [left, right]: [f32; 2]) {
    let elements = app.elements().into_iter();
    for element in elements.filter(|element| !element.label.is_empty()) {
        let [x, _, width, _] = element.frame;
        let fits = x >= left - 0.5 && x + width <= right + 0.5;
        let label = &element.label;
        assert!(fits, "{name}: {label:?} from {x} to {}", x + width);
    }
}

#[test]
fn nothing_is_wrong_with_any_sample_on_any_phone() {
    let told = SAMPLES.into_iter().map(|sample| {
        let explorer = Explorer::new(move || {
            authenticate_with(|_| Ok(()));
            let _asked = server::answer_with(200, server::HARBORS);
            match sample.name {
                "Chat" => drop(chat::answer()),
                "Films" => films::answer_slowly(),
                "Club" => club::open_its_site(),
                "Sign in" => sign_in::answer_with(200),
                _ => {}
            }
            run_one(sample.name)
        });
        (sample.name, explorer.steps(STEPS_FOR_EACH).report())
    });
    let wrong = told.filter(|(_, report)| !report.findings.is_empty());
    let wrong: Vec<String> = wrong.map(|it| format!("{}: {}", it.0, it.1)).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
