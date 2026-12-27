use std::time::Duration;

use aratu_components::{body, card, list_row, refreshable, stepper, theme};
use aratu_ui::{
    Element, Headless, Icon, column, row, safe_area, scroll, show, signal, sleep, spawn,
};

use crate::ink::{bounds, frame, middle, pixel_at};
use crate::phone::{SMALL, USUAL, enlarge, open};

const SQUARE: Icon =
    Icon::new(r##"<svg viewBox="0 0 24 24" fill="#000"><path d="M4 4H20V20H4Z"/></svg>"##);

#[test]
fn a_value_leaves_room_for_the_title() {
    let mut app = open(SMALL, || {
        let row = list_row("Language")
            .trailing(body("English (United States)"))
            .chevron();
        column().padding_edges(safe_area).child(row)
    });
    enlarge(&mut app, 2.0);
    let title = app.find("Language").map(|title| title.frame[2]);
    assert!(
        title.is_some_and(|width| width >= 100.0),
        "the title is {title:?} wide"
    );
}

#[test]
fn a_row_that_deletes_is_in_the_color_of_danger_until_it_is_off() {
    let is_off = signal(false);
    let mut app = open(USUAL, move || {
        let delete = list_row("Delete account").danger().disabled(is_off);
        column().padding_edges(safe_area).child(delete)
    });
    let title = frame(&app, "Delete account");
    let danger = theme::danger().0;
    let is_red = |app: &mut Headless| bounds(app, title, |pixel| pixel == danger).is_some();
    assert!(is_red(&mut app));
    is_off.set(true);
    app.settle();
    assert!(!is_red(&mut app));
}

#[test]
fn what_is_below_a_row_begins_and_ends_with_its_texts() {
    let mut app = open(USUAL, || {
        let read = row().height(4.0).accessibility_label("40% read");
        let book = list_row("Dune").subtitle("Frank Herbert").below(read);
        let book = book.leading(body("1")).trailing(body("Lent"));
        column().padding_edges(safe_area).child(book)
    });
    app.settle();
    let [title, author, read, lent] =
        ["Dune", "Frank Herbert", "40% read", "Lent"].map(|label| frame(&app, label));
    assert_eq!(read[0], title[0]);
    let under_author = read[1] - (author[1] + author[3]);
    assert!((under_author - 8.0).abs() < 0.01, "{under_author} points");
    let before_lent = lent[0] - (read[0] + read[2]);
    assert!((before_lent - 14.0).abs() < 0.01, "{before_lent} points");
}

#[test]
fn a_value_is_at_the_end_of_the_row_or_under_its_title() {
    let long = "English (United States)";
    for (phone, scale, is_beside) in [
        (USUAL, 1.0, true),
        (SMALL, 1.0, true),
        (USUAL, 2.0, false),
        (SMALL, 2.0, false),
    ] {
        let mut app = open(phone, move || {
            let row = list_row("Language").value(long).chevron();
            column().padding_edges(safe_area).child(row)
        });
        enlarge(&mut app, scale);
        app.settle();
        let (title, value) = (frame(&app, "Language"), frame(&app, long));
        let end = phone.size[0] - 16.0 - 18.0 * scale - 14.0;
        if is_beside {
            assert!(
                (value[0] + value[2] - end).abs() <= 1.0,
                "{value:?} to {end}"
            );
            let apart = middle(title)[1] - middle(value)[1];
            assert!(apart.abs() <= 1.0, "{title:?} beside {value:?}");
        } else {
            assert!(title[1] + title[3] <= value[1], "{title:?} over {value:?}");
            assert!((title[0] - value[0]).abs() <= 0.5);
        }
    }
}

#[test]
fn a_row_is_whole_while_there_is_nothing_at_its_end() {
    let is_marked = signal(false);
    let mut app = open(USUAL, move || {
        let mark = || show(is_marked, || row().size(24.0, 24.0));
        let rows = [
            list_row("English").trailing(mark()),
            list_row("Dutch").value("Offline").trailing(mark()),
            list_row("Danish").value("Online"),
        ];
        let rows = rows.map(Element::from);
        column().padding_edges(safe_area).children(rows)
    });
    let end = |app: &Headless, label: &str| {
        let [x, _, width, _] = frame(app, label);
        x + width
    };
    for (is_there, room) in [(false, 0.0), (true, 24.0 + 14.0), (false, 0.0)] {
        is_marked.set(is_there);
        app.settle();
        for (title, line) in [("English", 85.0), ("Dutch", 137.0), ("Danish", 189.0)] {
            let off = middle(frame(&app, title))[1] - line;
            assert!(off.abs() <= 0.5, "{title}, marked: {is_there}");
        }
        let before = end(&app, "Online") - end(&app, "Offline");
        assert!((before - room).abs() <= 0.5, "{before} and not {room}");
    }
}

#[test]
fn a_row_holds_its_value_at_any_width() {
    let width = signal(390.0);
    let mut app = open(USUAL, move || {
        let region = list_row("Region").value("United States");
        let rows = column().width(width).child(region);
        let rows = rows.child(list_row("Next"));
        column().padding_edges(safe_area).child(rows)
    });
    for pixels in 390..1_170 {
        width.set(pixels as f32 / 3.0);
        app.settle();
        let next = frame(&app, "Next")[1];
        for label in ["Region", "United States"] {
            let [x, y, wide, tall] = frame(&app, label);
            assert!(
                tall > 10.0 && y + tall <= next,
                "{label} in {}",
                width.get()
            );
            assert!(x + wide <= width.get(), "{label} in {}", width.get());
        }
    }
}

#[test]
fn a_long_value_leaves_the_arrow_in_the_row() {
    let mut app = open(SMALL, || {
        let row = list_row("Account").icon(SQUARE).value("ana@example.com");
        let marked = row.chevron();
        column().padding_edges(safe_area).child(marked)
    });
    enlarge(&mut app, 2.0);
    app.settle();
    let [_, y, _, height] = frame(&app, "Account");
    let muted = theme::muted_text().0;
    let row = [0.0, y - 10.0, 320.0, height + 80.0];
    let end = bounds(&mut app, row, |pixel| pixel == muted).expect("the value and the arrow");
    assert!(
        end[0] + end[2] <= 304.0,
        "it goes on to {}",
        end[0] + end[2]
    );
}

#[test]
fn a_row_that_is_tapped_is_read_with_its_value() {
    let language = signal("English");
    let app = open(USUAL, move || {
        let row = list_row("Language").value(language).chevron();
        column().padding_edges(safe_area).child(row.on_tap(|| {}))
    });
    assert_eq!(app.read(), ["Language, English"]);
    language.set("Português");
    assert_eq!(app.read(), ["Language, Português"]);
}

#[test]
fn a_stepper_goes_under_the_title_before_it_leaves_the_window() {
    let mut app = open(SMALL, || {
        let kilos = |weight: f64| format!("{weight:.1} kg");
        let weight = stepper(signal(62.5)).range(40.0..=150.0).text(kilos);
        let row = list_row("Weight").stepper(weight).value("today");
        column().padding_edges(safe_area).child(row)
    });
    enlarge(&mut app, 2.0);
    app.settle();
    let [x, _, width, _] = frame(&app, "Increase");
    assert!(x + width <= 320.0 - 16.0, "it ends at {}", x + width);
}

#[test]
fn a_pressed_row_stays_inside_of_the_corners_of_its_card() {
    let mut app = open(USUAL, || {
        let rows = ["First", "Second"].map(|name| Element::from(list_row(name).on_tap(|| {})));
        let card = card().padding(0.0).gap(0.0).children(rows);
        column()
            .padding_edges(safe_area)
            .child(column().padding(16.0).child(card))
    });
    let [x, y, ..] = frame(&app, "First");
    let corner = [x + 1.0, y + 1.0];
    let before = pixel_at(&mut app, corner);
    app.press(middle(frame(&app, "First")));
    app.advance(0.1);
    assert_eq!(
        pixel_at(&mut app, corner),
        before,
        "outside of the round corner"
    );
}

#[test]
fn a_row_does_not_light_up_as_a_scroll_begins() {
    let mut app = open(USUAL, || {
        let rows = (0..40).map(|at| Element::from(list_row(format!("Row {at}")).on_tap(|| {})));
        column()
            .padding_edges(safe_area)
            .child(scroll().flex(1.0).children(rows))
    });
    let place = [380.0, 420.0];
    let before = pixel_at(&mut app, place);
    app.press(place);
    let mut darkest = before;
    for step in 1..=6 {
        darkest = darkest.min(pixel_at(
            &mut app,
            [380.0, place[1] - 8.0 * (step - 1) as f32],
        ));
        app.move_finger([380.0, place[1] - 8.0 * step as f32], 1.0 / 60.0);
    }
    let by = before[0] - darkest[0];
    assert!(
        by <= 4,
        "darker by {by} under a finger that scrolls at once"
    );
}

#[test]
fn a_pull_while_a_list_loads_leaves_its_request_alone() {
    let (is_loading, answers) = (signal(false), signal(0));
    let mut app = open(USUAL, move || {
        let load = move || {
            spawn(async move {
                sleep(Duration::from_secs(2)).await;
                answers.set(answers.get() + 1);
                is_loading.set(false);
            });
        };
        let rows = (0..30).map(|at| Element::from(list_row(format!("Row {at}"))));
        refreshable(scroll().children(rows), is_loading, load).into()
    });
    app.drag([200.0, 100.0], [200.0, 300.0], 0.5);
    app.advance(0.3);
    app.drag([200.0, 100.0], [200.0, 130.0], 0.2);
    app.advance(10.0);
    assert_eq!((answers.get(), is_loading.get()), (1, false));
}
