//! A photo over the whole screen, without the bars of the phone.

use aratu_shell::{Appearance, BarIcons};

use crate::{
    Config, Element, Error, Headless, Rgba, Signal, Stack, column, hide_system_bars, row, run,
    safe_area, scroll, signal, stack, text,
};

fn photo(is_alone: Signal<bool>) -> Element {
    hide_system_bars(is_alone);
    let tools = text("Share").color(Rgba::WHITE).padding_edges(safe_area);
    let picture = row()
        .flex(1.0)
        .accessibility_label("Photo")
        .on_tap(move || is_alone.update(|is_alone| *is_alone = !*is_alone));
    column()
        .fill()
        .background(Rgba::rgb(70, 90, 110))
        .child(tools)
        .child(picture)
}

fn album() -> Result<(), Error> {
    run(Config::default(), || {
        let screens = Stack::new(false);
        stack(screens, move |is_photo| {
            if is_photo {
                return photo(signal(true));
            }
            let open = text("Album").on_tap(move || screens.push(true));
            column().fill().padding_edges(safe_area).child(open)
        })
    })
}

fn top_of(app: &Headless, label: &str) -> f32 {
    app.find(label).expect("it is on the screen").frame[1]
}

#[test]
fn the_bars_are_gone_while_the_photo_is_there() {
    let mut app = Headless::launch(album);
    assert!(!app.are_system_bars_hidden());
    app.tap("Album");
    app.settle();
    assert!(app.are_system_bars_hidden());
    app.go_back();
    app.settle();
    assert!(!app.are_system_bars_hidden());
}

#[test]
fn a_finger_that_only_looks_back_leaves_them_hidden() {
    let mut app = Headless::launch(album);
    app.tap("Album");
    app.settle();
    app.press([5.0, 400.0]);
    app.move_finger([60.0, 400.0], 0.2);
    assert!(app.are_system_bars_hidden(), "the photo is still there");
    app.move_finger([5.0, 400.0], 0.2);
    app.lift();
    app.settle();
    assert!(app.find("Share").is_some() && app.are_system_bars_hidden());
}

#[test]
fn nothing_moves_as_they_leave_and_come_back() {
    let mut app = Headless::launch(album);
    let (area, title) = (safe_area(), top_of(&app, "Album"));
    assert_eq!((area.top, area.bottom), (59.0, 34.0));
    app.tap("Album");
    app.settle();
    let tools = top_of(&app, "Share");
    assert_eq!(safe_area(), area);
    app.tap("Photo");
    assert!(!app.are_system_bars_hidden(), "a tap brings them back");
    assert_eq!((safe_area(), top_of(&app, "Share")), (area, tools));
    app.tap("Photo");
    app.go_back();
    app.settle();
    assert_eq!(top_of(&app, "Album"), title);
}

#[test]
fn a_picture_without_the_bars_has_the_island_alone() {
    let is_alone = signal(false);
    let mut app = Headless::launch(move || run(Config::default(), move || photo(is_alone)));
    let mut marks = |is_hidden| {
        is_alone.set(is_hidden);
        app.settle();
        let picture = app.picture();
        let is_black = |[x, y]: [usize; 2]| {
            let at = (y * 3 * picture.width() as usize + x * 3) * 4;
            picture.pixels()[at..at + 3] == [0; 3]
        };
        [[195, 30], [195, 834]].map(is_black)
    };
    assert_eq!(marks(false), [true, true], "the island and the indicator");
    assert_eq!(marks(true), [true, false]);
}

const TEAL: Rgba = Rgba::rgb(15, 118, 110);

fn page_with_header(color: Signal<Rgba>) -> Element {
    let header = row()
        .height(300.0)
        .shrink(0.0)
        .background(move || color.get());
    let rows = (0..20).map(|_| row().height(80.0).shrink(0.0));
    scroll().fill().child(header).children(rows)
}

#[test]
fn the_clock_can_be_read_on_what_is_under_it() {
    let color = signal(TEAL);
    let config = Config {
        dark_background: Some(Rgba::BLACK),
        ..Config::default()
    };
    let mut app = Headless::launch(move || run(config, move || page_with_header(color)));
    assert_eq!(app.status_bar_icons(), BarIcons::Light, "on a strong color");
    color.set(Rgba::rgb(250, 220, 90));
    app.settle();
    assert_eq!(app.status_bar_icons(), BarIcons::Dark, "on a pale one");
    color.set(TEAL);
    app.drag([200.0, 700.0], [200.0, 200.0], 0.3);
    app.settle();
    let icons = app.status_bar_icons();
    assert_eq!(icons, BarIcons::Dark, "the page is white below the header");
    app.set_appearance(Appearance::Dark);
    app.settle();
    let icons = app.status_bar_icons();
    assert_eq!(icons, BarIcons::Light, "and black on a dark phone");
}
