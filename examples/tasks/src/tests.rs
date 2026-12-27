use aratu::{Headless, Key, Modifiers};

use super::*;

fn open() -> (Headless, Tasks) {
    let tasks = Tasks::new(SAMPLES.len());
    let app = Headless::new(400.0, 900.0, 1.0, move || screen(tasks));
    (app, tasks)
}

fn visible_tasks(app: &mut Headless) -> Vec<String> {
    app.advance(5.0);
    let elements = app.elements().into_iter();
    let tasks = elements.filter(|element| element.role == Role::Button);
    tasks.map(|element| element.label).collect()
}

fn swipe_left(app: &mut Headless, task: &str, distance: f32, seconds: f32) {
    let [x, y, width, height] = app.find(task).expect("the task").frame;
    let from = [x + width * 0.8, y + height / 2.0];
    app.drag(from, [from[0] - distance, from[1]], seconds);
}

#[test]
fn a_new_task_is_added_at_the_top() {
    let (mut app, _) = open();
    assert_eq!(visible_tasks(&mut app), SAMPLES);
    app.tap("Something to do");
    app.type_text("Buy ice");
    app.press_key(Key::Enter, Modifiers::default());
    let tasks = visible_tasks(&mut app);
    assert_eq!((tasks[0].as_str(), tasks.len()), ("Buy ice", 10));
    assert!(app.find("10 left").is_some());
}

#[test]
fn completed_tasks_go_below_the_others_and_back() {
    let (mut app, _) = open();
    app.tap(SAMPLES[1]);
    app.advance(5.0);
    app.tap(SAMPLES[4]);
    assert!(app.find("7 left").is_some());
    let tasks = visible_tasks(&mut app);
    assert_eq!(tasks[..3], [SAMPLES[0], SAMPLES[2], SAMPLES[3]]);
    assert_eq!(tasks[7..], [SAMPLES[4], SAMPLES[1]]);
    app.tap(SAMPLES[1]);
    assert_eq!(visible_tasks(&mut app)[7..], [SAMPLES[1], SAMPLES[4]]);
}

#[test]
fn a_task_swiped_far_enough_is_deleted() {
    let (mut app, tasks) = open();
    swipe_left(&mut app, SAMPLES[2], 25.0, 0.6);
    assert_eq!(visible_tasks(&mut app).len(), 9, "not far enough");
    swipe_left(&mut app, SAMPLES[2], 280.0, 0.3);
    let visible = visible_tasks(&mut app);
    assert_eq!((tasks.remaining(), visible.len()), (8, 8));
    assert!(!visible.contains(&SAMPLES[2].to_owned()));
}

#[test]
fn the_script_edits_a_thousand_tasks() {
    let tasks = Tasks::new(1_000);
    let mut app = Headless::new(400.0, 900.0, 1.0, move || {
        edit_repeatedly(tasks);
        screen(tasks)
    });
    for _ in 0..400 {
        app.advance(0.05);
    }
    assert!(tasks.len() > 990);
    assert!(tasks.remaining() < tasks.len());
}

#[test]
fn a_task_that_is_held_is_put_in_another_place() {
    let (mut app, _) = open();
    app.tap(SAMPLES[8]);
    app.settle();
    let middle_of = |app: &Headless, task: &str| {
        let [x, y, width, height] = app.find(task).expect("the task").frame;
        [x + width / 2.0, y + height / 2.0]
    };
    let (from, to) = (middle_of(&app, SAMPLES[0]), middle_of(&app, SAMPLES[2]));
    app.drag_held(from, to, 0.3);
    let tasks = visible_tasks(&mut app);
    assert_eq!(tasks[..3], [SAMPLES[1], SAMPLES[2], SAMPLES[0]]);

    let (from, to) = (middle_of(&app, SAMPLES[1]), middle_of(&app, SAMPLES[8]));
    app.drag_held(from, [to[0], to[1] + 30.0], 0.3);
    let tasks = visible_tasks(&mut app);
    assert_eq!(tasks[7..], [SAMPLES[1], SAMPLES[8]], "above the ones done");
}

#[test]
fn nothing_is_wrong_on_any_phone() {
    aratu::explorer::explore(|| run(Arguments::from_script(None)));
}
