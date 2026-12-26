use aratu_components::{nav_bar, sheet};
use aratu_ui::{Element, Icon, Stack, column, on_back, signal, stack};

use crate::ink::frame;
use crate::phone::{SMALL, open};

const NO_ICON: Icon = Icon::new("");

#[test]
fn a_title_takes_the_room_that_is_free() {
    let app = open(SMALL, || {
        let bar = nav_bar("Shopping list").on_back(|| {});
        let bar = bar
            .action(NO_ICON, "Share", || {})
            .action(NO_ICON, "Edit", || {});
        column().child(bar.action(NO_ICON, "More", || {}))
    });
    let title = frame(&app, "Shopping list")[2];
    let free = frame(&app, "Share")[0] - 48.0;
    assert!(title >= 100.0, "it has {title} of {free} points");
}

#[test]
fn a_bar_leads_back_from_a_screen_that_was_opened() {
    let screens = Stack::new("Harbors");
    let mut app = open(SMALL, move || {
        stack(screens, |name| column().child(nav_bar(name)))
    });
    assert_eq!(app.read(), ["Harbors"], "nowhere to go from the first one");
    screens.push("Santos");
    app.settle();
    assert_eq!(app.read(), ["Santos", "Back"]);
    app.tap("Back");
    app.settle();
    assert_eq!(app.read(), ["Harbors"]);
}

#[test]
fn a_bar_goes_back_as_the_system_does() {
    let (screens, is_changed) = (Stack::new("Harbors"), signal(true));
    let mut app = open(SMALL, move || {
        stack(screens, move |name| {
            if name == "Edit" {
                on_back(is_changed, move || is_changed.set(false));
            }
            column().child(nav_bar(name))
        })
    });
    screens.push("Edit");
    app.settle();
    app.tap("Back");
    app.settle();
    let was_asked = !is_changed.get();
    assert!(was_asked && app.find("Edit").is_some());
    app.tap("Back");
    app.settle();
    assert_eq!(app.read(), ["Harbors"]);
}

#[test]
fn a_bar_leads_nowhere_in_a_sheet_or_where_it_is_told_so() {
    let screens = Stack::with_screens("Harbors", ["Santos"]);
    let app = open(SMALL, move || {
        let choice = || Element::from(nav_bar("Choose"));
        stack(screens, move |name| {
            let bar = nav_bar(name).without_back();
            column().child(bar).child(sheet(signal(true), choice))
        })
    });
    assert!(app.find("Choose").is_some() && app.find("Back").is_none());
}
