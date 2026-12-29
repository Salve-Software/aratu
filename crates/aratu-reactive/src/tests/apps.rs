use std::cell::{Cell, RefCell};
use std::rc::Rc;

use super::counter;
use crate::apps::{AppId, is_at_work, run_waiting};
use crate::{Signal, batch, effect, memo, on_cleanup, scope, signal, signal_per_app, unowned};

fn app() -> (AppId, Rc<Cell<u32>>) {
    let (wakes, wake) = counter();
    (AppId::open(wake), wakes)
}

fn turn<R>(app: AppId, act: impl FnOnce() -> R) -> R {
    app.make_current();
    run_waiting();
    act()
}

fn shown(what: impl Fn() -> i32 + 'static) -> Rc<Cell<i32>> {
    let shown = Rc::new(Cell::new(0));
    let sink = Rc::clone(&shown);
    effect(move || sink.set(what()));
    shown
}

#[test]
fn what_another_app_changes_is_shown_in_the_next_turn() {
    let count = signal(1);
    let [(list, list_wakes), (editor, editor_wakes)] = [app(), app()];
    let in_list = turn(list, || shown(move || count.get()));
    let in_editor = turn(editor, || shown(move || count.get() * 10));

    count.set(2);
    assert_eq!((in_list.get(), in_editor.get()), (1, 20));
    count.set(3);
    assert_eq!((in_list.get(), in_editor.get()), (1, 30));
    assert_eq!((list_wakes.get(), editor_wakes.get()), (1, 0), "once");

    turn(list, || {});
    assert_eq!(in_list.get(), 3);
    count.set(4);
    assert_eq!((in_list.get(), in_editor.get()), (4, 30));
    assert_eq!((list_wakes.get(), editor_wakes.get()), (1, 1));
}

#[test]
fn what_an_effect_made_is_cleaned_in_a_turn_of_its_app() {
    let screen = signal(1);
    let current = Rc::new(Cell::new("list"));
    let cleaned_by = Rc::new(RefCell::new(Vec::new()));
    let [(list, _), (editor, _)] = [app(), app()];
    turn(list, || {
        let (current, cleaned_by) = (Rc::clone(&current), Rc::clone(&cleaned_by));
        effect(move || {
            screen.get();
            let (current, cleaned_by) = (Rc::clone(&current), Rc::clone(&cleaned_by));
            on_cleanup(move || cleaned_by.borrow_mut().push(current.get()));
        })
    });
    current.set("editor");
    turn(editor, || screen.set(2));
    assert!(cleaned_by.borrow().is_empty());
    current.set("list");
    turn(list, || {});
    assert_eq!(*cleaned_by.borrow(), ["list"]);
}

#[test]
fn a_memo_that_apps_share_is_right_in_each() {
    let count = signal(1);
    let double = memo(move || count.get() * 2);
    let [(list, _), (editor, _)] = [app(), app()];
    let in_list = turn(list, || shown(move || double.get()));
    let in_editor = turn(editor, || shown(move || double.get() + 1));
    count.set(5);
    assert_eq!((in_list.get(), in_editor.get()), (2, 11));
    turn(list, || {});
    assert_eq!(in_list.get(), 10);
}

#[test]
fn each_app_has_its_own_value_of_a_signal_that_says_so() {
    let width = signal_per_app(|| 0);
    let [(list, list_wakes), (editor, editor_wakes)] = [app(), app()];
    let in_list = turn(list, || {
        width.set(390);
        shown(move || width.get())
    });
    let in_editor = turn(editor, || {
        assert_eq!(width.get(), 0, "at first");
        width.set(200);
        shown(move || width.get())
    });
    width.set(210);
    assert_eq!((in_list.get(), in_editor.get()), (390, 210));
    turn(list, || assert_eq!(width.get(), 390));
    width.update(|width| *width += 1);
    assert_eq!((in_list.get(), in_editor.get()), (391, 210));
    turn(editor, || assert_eq!(width.get(), 210));
    assert_eq!((list_wakes.get(), editor_wakes.get()), (0, 0));

    let height = turn(editor, || signal_per_app(|| 7));
    height.set(8);
    turn(list, || {
        assert_eq!(height.get(), 7, "of an app that was there");
    });
    editor.close();
    let (another, _) = app();
    turn(another, || assert_eq!((width.get(), height.get()), (0, 7)));
}

#[test]
fn what_belongs_to_no_screen_goes_on_after_its_app() {
    let count = signal(1);
    let [(list, _), (editor, _)] = [app(), app()];
    let (kept, (screen, in_screen)) = turn(list, || {
        let kept = unowned(|| shown(move || count.get()));
        (kept, scope(|| shown(move || count.get())))
    });
    turn(editor, || count.set(2));
    assert_eq!((kept.get(), in_screen.get()), (1, 1), "they wait");
    screen.dispose();
    list.close();
    assert_eq!((kept.get(), in_screen.get()), (2, 1));
    count.set(3);
    assert_eq!((kept.get(), in_screen.get()), (3, 1));
}

#[test]
fn no_app_comes_in_the_middle_of_an_effect() {
    let (list, _) = app();
    turn(list, || {
        assert!(!is_at_work());
        let seen = Rc::new(Cell::new(false));
        let sink = Rc::clone(&seen);
        effect(move || sink.set(is_at_work()));
        assert!(seen.get());
        assert!(batch(is_at_work));
        assert!(scope(is_at_work).1);
        assert!(!is_at_work());
    });
}

#[test]
fn a_thread_with_no_app_is_as_ever() {
    let count = signal(1);
    let own = signal_per_app(|| 5);
    let sum = shown(move || count.get() + own.get());
    count.set(2);
    own.set(6);
    assert_eq!(sum.get(), 8);
}

// Each app shows sums of signals, its own and those of all, and is compared with the sums themselves.
#[test]
fn apps_that_take_turns_at_random_show_what_there_is() {
    struct Screen {
        app: AppId,
        reads: Vec<usize>,
        shown: Rc<Cell<i32>>,
        width: i32,
    }

    let sum = |signals: &[Signal<i32>], reads: &[usize]| -> i32 {
        reads.iter().map(|at| signals[*at].get_untracked()).sum()
    };
    let mut state = 0x9e37_79b9_u32;
    let mut next = move |below: usize| {
        state = state.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        (state >> 16) as usize % below
    };
    for _ in 0..200 {
        let signals: Vec<Signal<i32>> = (0..5).map(signal).collect();
        let width = signal_per_app(|| 0);
        let mut screens: Vec<Screen> = (0..3)
            .map(|_| {
                let app = AppId::open(|| {});
                let reads: Vec<usize> = (0..3).map(|_| next(signals.len())).collect();
                let read: Vec<_> = reads.iter().map(|at| signals[*at]).collect();
                let shown = turn(app, || {
                    let total = memo(move || read.iter().map(|one| one.get()).sum::<i32>());
                    shown(move || total.get() + width.get())
                });
                Screen {
                    app,
                    reads,
                    shown,
                    width: 0,
                }
            })
            .collect();
        for _ in 0..40 {
            let at = next(screens.len());
            let value = next(100) as i32;
            let which = next(signals.len() + 1);
            let screen = &mut screens[at];
            turn(screen.app, || {
                if let Some(signal) = signals.get(which) {
                    signal.set(value);
                } else {
                    width.set(value);
                    screen.width = value;
                }
            });
            let expected = sum(&signals, &screen.reads) + screen.width;
            assert_eq!(screen.shown.get(), expected, "the current one");
        }
        for screen in &screens {
            turn(screen.app, || {});
            let expected = sum(&signals, &screen.reads) + screen.width;
            assert_eq!(screen.shown.get(), expected, "in its turn");
            screen.app.close();
        }
    }
}
