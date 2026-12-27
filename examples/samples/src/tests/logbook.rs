use aratu::Headless;

use super::{in_light_and_dark, open, run_one, save};

fn add(app: &mut Headless, fish: &str) {
    app.tap("Add a catch");
    app.settle();
    app.tap("Fish");
    app.type_text(fish);
    app.increase("Weight");
    app.tap("Add");
    app.settle();
}

#[test]
fn what_is_added_and_deleted_is_in_the_sum_and_on_the_disk() {
    let mut app = open("Logbook");
    app.settle();
    assert!(app.find("No catch yet").is_some());
    add(&mut app, "Sea bass");
    add(&mut app, "Grouper");
    assert!(app.find("3.0 kg in all").is_some(), "{:?}", app.read());
    app.act("Grouper", "Delete");
    app.settle();
    assert!(app.find("1.5 kg in all").is_some(), "{:?}", app.read());

    app.relaunch(|| run_one("Logbook"));
    app.settle();
    assert!(app.find("Sea bass").is_some(), "{:?}", app.read());
}

#[test]
fn a_catch_has_a_name() {
    let mut app = open("Logbook");
    app.tap("Add a catch");
    app.settle();
    app.tap("Add");
    app.settle();
    assert!(app.find("Which fish was it?").is_some());
}

#[test]
fn pictures() {
    in_light_and_dark("Logbook", |app, look| {
        app.settle();
        save(app, &format!("logbook-empty-{look}"));
        for fish in ["Sea bass", "Grouper", "Mullet"] {
            add(app, fish);
        }
        save(app, &format!("logbook-{look}"));
        app.tap("Add a catch");
        app.settle();
        save(app, &format!("logbook-add-{look}"));
    });
}
