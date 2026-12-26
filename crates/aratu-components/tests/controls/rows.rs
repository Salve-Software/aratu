use std::time::Duration;

use aratu_components::{body, card, list_row, refreshable};
use aratu_ui::{Element, column, safe_area, scroll, signal, sleep, spawn};

use crate::ink::{frame, middle, pixel_at};
use crate::phone::{SMALL, USUAL, enlarge, open};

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
