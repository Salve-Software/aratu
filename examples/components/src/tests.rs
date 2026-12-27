use std::collections::BTreeSet;
use std::fs;
use std::path::Path;

use aratu::components::Theme;
use aratu::explorer::{Explorer, Rule};
use aratu::{Appearance, Headless, Stack, appearance, signal};

use super::{Arguments, Screen, app, run, sample_screen, samples};

const STEPS_FOR_EACH: usize = 200;

fn open_at(name: &str) -> Headless {
    let mut app = Headless::new(390.0, 3_000.0, 2.0, app);
    app.tap(name);
    app.settle();
    app
}

#[test]
fn every_file_of_a_sample_is_in_the_gallery() {
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/samples");
    let files = fs::read_dir(directory).expect("the samples");
    let files = files.map(|file| fs::read_to_string(file.expect("a file").path()));
    let files: BTreeSet<String> = files.map(|file| file.expect("a text")).collect();
    let shown = samples::GROUPS.iter().flat_map(|(_, samples)| *samples);
    let shown: BTreeSet<String> = shown.map(|sample| sample.source.to_owned()).collect();
    assert!(
        files == shown,
        "{} files, {} shown",
        files.len(),
        shown.len()
    );
}

#[test]
fn every_sample_fits_a_small_screen_and_has_its_code() {
    for (_, samples) in samples::GROUPS {
        for sample in *samples {
            let mut app = Headless::new(320.0, 3_000.0, 2.0, app);
            app.tap(sample.name);
            app.settle();
            let elements = app.elements();
            let code = elements
                .iter()
                .find(|element| element.label.contains("fn sample()"));
            assert!(code.is_some(), "{}: its code", sample.name);
            for element in elements
                .iter()
                .filter(|element| !element.label.contains("fn sample()"))
            {
                let [x, _, width, _] = element.frame;
                let fits = x >= 0.0 && x + width <= 320.5;
                assert!(fits, "{}: {}", sample.name, element.label);
            }
        }
    }
}

#[test]
fn the_settings_make_the_app_dark_until_it_follows_the_system_again() {
    let mut app = open_at("A page of settings");
    for (name, expected) in [("Dark", Appearance::Dark), ("System", Appearance::Light)] {
        app.tap(name);
        app.settle();
        assert_eq!(appearance(), expected);
    }
}

#[test]
fn a_button_is_busy_until_its_work_is_done() {
    let mut app = open_at("Button");
    app.tap("Save");
    app.advance(0.5);
    let is_off = |app: &Headless| app.find("Save").expect("the button").state.disabled;
    assert!(is_off(&app));
    app.advance(1.5);
    assert!(!is_off(&app));
}

#[test]
fn an_account_needs_every_field() {
    let mut app = open_at("A form");
    let is_disabled = |app: &Headless| {
        let create = app.find("Create account").expect("the button");
        create.state.disabled
    };
    for (field, text) in [
        ("Name", "Ana"),
        ("Email", "ana@example"),
        ("Password", "crabs"),
    ] {
        app.tap(field);
        app.type_text(text);
    }
    app.tap("I accept the terms");
    assert!(is_disabled(&app));
    assert!(app.find("At least 8 characters").is_some());

    app.tap("Email");
    app.type_text(".com");
    app.tap("Password");
    app.type_text("abc");
    app.settle();
    assert!(!is_disabled(&app));
    app.tap("Create account");
    app.advance(1.0);
    assert!(app.find("Welcome, Ana").is_some());
}

#[test]
fn a_day_and_an_hour_are_chosen() {
    let mut app = open_at("Calendar");
    app.tap("January 20, 2026");
    app.settle();
    assert!(app.find("2026-01-20").is_some());

    let mut app = open_at("Time picker");
    let [x, y, w, h] = app.find("Hour").expect("a wheel").frame;
    app.tap_at(x + w / 2.0, y + h / 2.0 - 38.0);
    app.settle();
    assert!(app.find("Wake me at 08:30").is_some());
}

#[test]
fn a_page_that_failed_is_loaded_again() {
    let mut app = open_at("Empty, failed, loading");
    app.tap("Failed");
    app.settle();
    app.tap("Try again");
    app.settle();
    assert!(app.find("Loading your notes").is_some());
}

#[test]
fn a_boat_is_found_by_its_name() {
    let mut app = open_at("Search field");
    let has = |app: &Headless, label: &str| app.read().iter().any(|read| read == label);
    app.tap("Search boats");
    app.type_text("cur");
    app.settle();
    assert!(has(&app, "Curlew") && !has(&app, "Egret"));
    app.type_text("!");
    app.settle();
    assert!(has(&app, "No such boat"));
    app.tap("Clear text");
    app.settle();
    assert!(has(&app, "Egret"));
}

#[test]
fn a_badge_leaves_once_everything_is_read() {
    let mut app = open_at("Badge");
    let unread = |app: &Headless| app.find("Notifications").expect("the bell").value;
    app.tap("One more");
    app.settle();
    assert_eq!(unread(&app), "4");
    app.tap("Notifications");
    app.settle();
    assert_eq!(unread(&app), "");
}

#[test]
fn a_boat_that_is_held_is_deleted_from_its_menu() {
    let mut app = open_at("Context menu");
    app.hold("Barnacle");
    app.settle();
    app.tap("Delete");
    app.settle();
    let boats = app.read().into_iter();
    let boats = boats.filter(|read| ["Albatross", "Barnacle", "Curlew"].contains(&&**read));
    assert_eq!(boats.collect::<Vec<_>>(), ["Albatross", "Curlew"]);
}

#[test]
fn an_archived_note_comes_back() {
    let mut app = open_at("Toast");
    app.tap("Archive one");
    app.tap("Archive one");
    app.settle();
    let has = |app: &Headless, label: &str| app.read().iter().any(|read| read == label);
    assert!(has(&app, "1 notes"));
    app.tap("Undo");
    app.settle();
    assert!(has(&app, "2 notes") && !has(&app, "Undo"));
}

#[test]
fn a_boat_is_put_in_another_place_by_its_handle() {
    let mut app = open_at("Rows in order");
    let place = |app: &Headless, boat: &str| app.find(boat).expect("a boat").frame;
    let [_, first, ..] = place(&app, "Albatross");
    let [x, y, width, height] = place(&app, "Curlew");
    let handle = [x + width + 30.0, y + height / 2.0];
    app.drag(handle, [handle[0], first], 0.3);
    app.settle();
    assert_eq!(place(&app, "Curlew")[1], first);
}

fn explorer(run: impl Fn() -> Result<(), aratu::Error> + Send + Sync + 'static) -> Explorer {
    Explorer::new(run)
        .allow(Rule::LoadsForever, "samples/empty_state.rs")
        .allow(Rule::LoadsForever, "samples/spinner.rs")
}

#[test]
fn nothing_is_wrong_on_any_phone() {
    explorer(|| run(Arguments::from_script(None))).explore();
}

#[test]
fn nothing_is_wrong_with_any_component_on_any_phone() {
    let samples = samples::GROUPS.iter().flat_map(|(_, samples)| *samples);
    let told = samples.map(|sample| {
        let open = move || {
            let screens = Stack::new(Screen::Sample(sample.name.into()));
            sample_screen(screens, *sample, signal(None))
        };
        let explorer = explorer(move || aratu::run(Theme::default().config(), open));
        (sample.name, explorer.steps(STEPS_FOR_EACH).report())
    });
    let wrong = told.filter(|(_, report)| !report.findings.is_empty());
    let wrong: Vec<String> = wrong.map(|it| format!("{}: {}", it.0, it.1)).collect();
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}
