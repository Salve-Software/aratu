//! A board used as with a finger: jobs go from one list to another, and stay there.

use super::*;

fn list_with(app: &Headless, job: &str) -> usize {
    let [x, _] = center_of(app, job);
    let starts = ["To do", "Under way", "Done"].map(|stage| Some(app.find(stage)?.frame[0]));
    let last = starts
        .into_iter()
        .rposition(|start| start.is_some_and(|start| start <= x));
    last.expect("a list")
}

#[test]
fn a_job_goes_to_the_next_list_and_is_there_as_the_app_opens_again() {
    let mut app = open("Board");
    assert_eq!(list_with(&app, "Paint the hull"), 0);
    let (from, to) = (
        center_of(&app, "Paint the hull"),
        center_of(&app, "Oil the winch"),
    );
    app.drag_held(from, to, 0.4);
    app.settle();
    assert_eq!(list_with(&app, "Paint the hull"), 1);
    app.relaunch(|| run_one("Board"));
    assert_eq!(list_with(&app, "Paint the hull"), 1);
}

#[test]
fn near_the_edge_the_board_goes_on_to_the_last_list() {
    let mut app = open("Board");
    let [x, y] = center_of(&app, "Mend the sail");
    app.press([x, y]);
    app.advance(0.6);
    app.move_finger([380.0, y + 10.0], 0.4);
    app.advance(2.0);
    app.lift();
    app.settle();
    assert_eq!(list_with(&app, "Mend the sail"), 2);
    let [_, sail] = center_of(&app, "Mend the sail");
    let [_, deck] = center_of(&app, "Tar the deck");
    assert!(sail < deck, "it is the first there");
}

#[test]
fn a_job_is_thrown_away() {
    let mut app = open("Board");
    let [x, y] = center_of(&app, "New ropes");
    app.press([x, y]);
    app.advance(0.6);
    app.move_finger([x, 760.0], 0.4);
    app.lift();
    app.settle();
    assert!(app.find("New ropes").is_none());
    app.relaunch(|| run_one("Board"));
    assert!(app.find("New ropes").is_none() && app.find("Mend the sail").is_some());
}

#[test]
fn pictures() {
    in_light_and_dark("Board", |app, look| {
        save(app, &format!("board-{look}"));
        let [x, y] = center_of(app, "Paint the hull");
        app.press([x, y]);
        app.advance(0.6);
        app.move_finger([x + 130.0, y - 30.0], 0.3);
        save(app, &format!("board-dragged-{look}"));
        app.move_finger([375.0, y], 0.2);
        app.advance(1.0);
        save(app, &format!("board-scrolled-{look}"));
        app.move_finger([250.0, 760.0], 0.2);
        app.advance(0.5);
        save(app, &format!("board-trash-{look}"));
    });
}
