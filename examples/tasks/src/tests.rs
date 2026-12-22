use aratu_ui::{Headless, Key, Modifiers};

use super::*;

fn open() -> (Headless, Tasks) {
    let tasks = Tasks::new(FIRST.len());
    let app = Headless::new(400.0, 900.0, 1.0, move || screen(tasks));
    (app, tasks)
}

/// The tasks as they are read, from the top, once nothing moves.
fn read(app: &mut Headless) -> Vec<String> {
    app.advance(5.0);
    let elements = app.elements().into_iter();
    let tasks = elements.filter(|element| element.role == Role::Button);
    tasks.map(|element| element.label).collect()
}

#[test]
fn what_is_written_is_put_on_top() {
    let (mut app, _) = open();
    assert_eq!(read(&mut app), FIRST);
    app.tap("Something to do");
    app.type_text("Buy ice");
    app.press_key(Key::Enter, Modifiers::default());
    let read = read(&mut app);
    assert_eq!((read[0].as_str(), read.len()), ("Buy ice", 10));
    assert!(app.find("10 left").is_some());
}

#[test]
fn what_is_done_goes_under_the_rest_and_back() {
    let (mut app, _) = open();
    app.tap(FIRST[1]);
    app.advance(5.0);
    app.tap(FIRST[4]);
    assert!(app.find("7 left").is_some());
    let order = read(&mut app);
    assert_eq!(order[..3], [FIRST[0], FIRST[2], FIRST[3]]);
    assert_eq!(order[7..], [FIRST[4], FIRST[1]]);
    app.tap(FIRST[1]);
    assert_eq!(read(&mut app)[7..], [FIRST[1], FIRST[4]]);
}

#[test]
fn a_task_dragged_far_enough_is_taken_out() {
    let (mut app, tasks) = open();
    let place = |app: &Headless, words: &str| {
        let [x, y, w, h] = app.find(words).expect("the task").frame;
        [x + w * 0.8, y + h / 2.0]
    };
    let from = place(&app, FIRST[2]);
    app.drag(from, [from[0] - 60.0, from[1]], 0.6);
    assert_eq!(read(&mut app).len(), 9, "not far enough");
    let from = place(&app, FIRST[2]);
    app.drag(from, [from[0] - 250.0, from[1]], 0.3);
    app.advance(0.05);
    assert_eq!(tasks.left(), 9, "it goes aside first");
    let left = read(&mut app);
    assert_eq!((tasks.left(), left.len()), (8, 8));
    assert!(!left.contains(&FIRST[2].to_owned()));
}

#[test]
fn a_thousand_tasks_are_worked_on() {
    let tasks = Tasks::new(1_000);
    let mut app = Headless::new(400.0, 900.0, 1.0, move || {
        work(tasks, 0);
        screen(tasks)
    });
    for _ in 0..400 {
        app.advance(0.05);
    }
    let all = tasks.all.get_untracked();
    assert!(all.len() > 990 && all.iter().any(|task| task.done));
    assert_eq!(tasks.left(), all.iter().filter(|task| !task.done).count());
}
