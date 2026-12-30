use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, mpsc};
use std::time::Duration;

use crate::task::{run_ready, set_waker};
use crate::{
    Headless, Signal, background, column, effect, listen, reply, scope, show, signal, sleep, spawn,
    text, untrack,
};

struct DropFlag(Rc<Cell<bool>>);

impl Drop for DropFlag {
    fn drop(&mut self) {
        self.0.set(true);
    }
}

#[test]
fn what_is_worked_out_on_another_thread_shows_once_it_is_there() {
    let answer = signal(None);
    let (go_on, may_go_on) = mpsc::channel();
    let mut app = Headless::new(200.0, 100.0, 1.0, move || {
        spawn(async move {
            let here = std::thread::current().id();
            let work = move || {
                may_go_on.recv().expect("the test looks first");
                (6 * 7, std::thread::current().id())
            };
            let (made, there) = background(work).await;
            assert!(here != there && here == std::thread::current().id());
            answer.set(Some(made));
        });
        column().child(text(move || match answer.get() {
            Some(answer) => format!("{answer}"),
            None => String::from("..."),
        }))
    });
    assert_eq!(app.read(), ["..."]);
    go_on.send(()).expect("the work waits");
    app.settle();
    assert_eq!(app.read(), ["42"]);
}

#[test]
fn an_app_settles_when_what_one_task_brought_about_is_done_too() {
    let (first, second) = (signal(0), signal(0));
    let mut app = Headless::new(200.0, 100.0, 1.0, move || {
        spawn(async move { first.set(background(|| 1).await) });
        effect(move || {
            if first.get() > 0 {
                spawn(async move { second.set(background(|| 2).await) });
            }
        });
        column()
    });
    app.settle();
    assert_eq!(second.get(), 2);
}

#[test]
fn a_task_is_dropped_with_the_scope_it_was_asked_in() {
    let (open, steps) = (signal(true), signal(0));
    let dropped = Rc::new(Cell::new(false));
    let flag = Rc::clone(&dropped);
    let mut app = Headless::new(200.0, 100.0, 1.0, move || {
        show(
            move || open.get(),
            move || {
                let guard = DropFlag(Rc::clone(&flag));
                spawn(async move {
                    let _guard = guard;
                    loop {
                        sleep(Duration::from_secs(1)).await;
                        steps.update(|steps| *steps += 1);
                    }
                });
                text("open")
            },
        )
    });
    app.advance(3.5);
    assert_eq!((steps.get(), dropped.get()), (3, false));
    open.set(false);
    app.advance(3.5);
    assert_eq!((steps.get(), dropped.get()), (3, true));
}

#[test]
fn an_effect_that_runs_again_leaves_what_it_was_waiting_for() {
    let typed = signal(String::new());
    let sought = Rc::new(RefCell::new(Vec::new()));
    let seen = Rc::clone(&sought);
    let mut app = Headless::new(200.0, 100.0, 1.0, move || {
        effect(move || {
            let (typed, sought) = (typed.get(), Rc::clone(&sought));
            spawn(async move {
                sleep(Duration::from_millis(200)).await;
                sought.borrow_mut().push(typed);
            });
        });
        column()
    });
    for letters in ["t", "ti", "tid", "tide"] {
        typed.set(letters.into());
        app.advance(0.1);
    }
    app.advance(0.3);
    assert_eq!(*seen.borrow(), ["tide"]);
}

#[test]
fn what_a_step_changes_is_told_once_and_what_it_reads_is_not_followed() {
    let (one, other, read) = (signal(0), signal(0), signal(0));
    let runs = Rc::new(Cell::new(0));
    let count = Rc::clone(&runs);
    let spawns = Rc::new(Cell::new(0));
    let asked = Rc::clone(&spawns);
    let mut app = Headless::new(200.0, 100.0, 1.0, move || {
        effect(move || {
            let _ = (one.get(), other.get());
            count.set(count.get() + 1);
        });
        effect(move || {
            asked.set(asked.get() + 1);
            spawn(async move {
                let now = read.get();
                one.set(now + 1);
                other.set(now + 1);
            });
        });
        column()
    });
    assert_eq!((runs.get(), spawns.get()), (2, 1));
    read.set(5);
    app.advance(0.1);
    assert_eq!((runs.get(), spawns.get()), (2, 1));
}

#[test]
fn what_a_task_creates_goes_with_the_scope_it_was_asked_in() {
    let open = signal(true);
    let made: Rc<Cell<Option<Signal<u32>>>> = Rc::default();
    let kept = Rc::clone(&made);
    let mut app = Headless::new(200.0, 100.0, 1.0, move || {
        show(
            move || open.get(),
            move || {
                let kept = Rc::clone(&kept);
                spawn(async move {
                    sleep(Duration::from_millis(100)).await;
                    kept.set(Some(signal(7)));
                });
                text("open")
            },
        )
    });
    app.advance(0.2);
    let made = made.get().expect("a signal");
    assert_eq!(made.get(), 7, "though the task is done");
    open.set(false);
    app.advance(0.1);
    assert!(!made.is_alive());
}

#[test]
fn a_task_that_waits_is_cancelled_and_one_that_is_done_is_not() {
    let steps = signal(0);
    let task = spawn(async move {
        steps.set(1);
        sleep(Duration::from_mins(1)).await;
        steps.set(2);
    });
    run_ready();
    assert_eq!(untrack(|| steps.get()), 1);
    assert!(task.cancel());
    assert!(!task.cancel());
    let done = spawn(async {});
    run_ready();
    assert!(!done.cancel());
}

#[test]
fn a_task_may_end_its_own_scope() {
    let open = signal(true);
    let mut app = Headless::new(200.0, 100.0, 1.0, move || {
        show(
            move || open.get(),
            move || {
                spawn(async move {
                    sleep(Duration::from_millis(100)).await;
                    open.set(false);
                    sleep(Duration::from_millis(100)).await;
                    panic!("it goes no further");
                });
                text("open")
            },
        )
    });
    assert_eq!(app.read(), ["open"]);
    app.advance(1.0);
    assert!(app.read().is_empty());
}

#[test]
fn the_shell_is_woken_once_for_all_that_is_ready() {
    let wakes = Arc::new(AtomicU32::new(0));
    let counted = Arc::clone(&wakes);
    set_waker(aratu_shell::Waker::new(move || {
        counted.fetch_add(1, Ordering::Relaxed);
    }));
    let done = signal(0);
    for _ in 0..3 {
        spawn(async move {
            background(|| {}).await;
            done.update(|done| *done += 1);
        });
    }
    assert_eq!(wakes.load(Ordering::Relaxed), 1);
    run_ready();
    while done.get() < 3 {
        let before = wakes.load(Ordering::Relaxed);
        while wakes.load(Ordering::Relaxed) == before && done.get() < 3 {
            std::thread::yield_now();
            run_ready();
        }
    }
    let wakes = wakes.load(Ordering::Relaxed);
    assert!(
        wakes <= 4,
        "{wakes}, and none for what was done before it was awaited"
    );
}

#[test]
#[should_panic(expected = "a bad day")]
fn what_goes_wrong_in_the_background_goes_wrong_here() {
    let mut app = Headless::new(200.0, 100.0, 1.0, || {
        spawn(async {
            background(|| panic!("a bad day")).await;
        });
        column()
    });
    app.settle();
}

#[test]
fn what_any_thread_tells_is_heard_in_order_while_someone_listens() {
    let received = signal(Vec::new());
    let open = signal(true);
    let slot = Rc::new(RefCell::new(None));
    let slot_inside = Rc::clone(&slot);
    let listener = move || {
        let sender = listen(move |value: u32| received.update(|received| received.push(value)));
        slot_inside.replace(Some(sender));
        column()
    };
    let mut app = Headless::new(200.0, 100.0, 1.0, move || {
        column().child(show(move || open.get(), listener))
    });
    let sender = slot.take().expect("the listener is mounted");
    assert!(sender.is_heard());
    sender.send(0);
    let other = sender.clone();
    let thread = std::thread::spawn(move || (1..100).for_each(|value| other.send(value)));
    thread.join().expect("the thread sent every value");
    app.settle();
    assert_eq!(received.get(), (0..100).collect::<Vec<_>>());

    open.set(false);
    app.settle();
    sender.send(100);
    app.settle();
    assert_eq!(received.get().len(), 100, "the listener is gone");
    assert!(!sender.is_heard());
}

#[test]
fn what_is_told_to_nobody_is_dropped_at_once() {
    let (listener, sender) = scope(|| listen(|_: Rc<()>| ()));
    let told = Rc::new(());
    sender.send(Rc::clone(&told));
    assert_eq!(Rc::strong_count(&told), 2, "it waits for a turn");
    listener.dispose();
    assert_eq!(Rc::strong_count(&told), 1);
    sender.send(Rc::clone(&told));
    assert_eq!(Rc::strong_count(&told), 1);
}

#[test]
fn a_reply_comes_from_any_thread_or_is_none_once_nobody_can_give_it() {
    let came = signal(Vec::new());
    let wait = move |reply: crate::Reply<u32>| {
        spawn(async move {
            let given = reply.await;
            came.update(|came| came.push(given));
        });
    };
    let mut app = Headless::new(200.0, 100.0, 1.0, column);
    let ((given, one), (left, other)) = (reply(), reply());
    wait(one);
    wait(other);
    app.settle();
    assert_eq!(came.get(), []);
    let gave = std::thread::spawn(move || given.send(7));
    gave.join().expect("it gave it");
    app.settle();
    assert_eq!(came.get(), [Some(7)]);
    drop(left);
    app.settle();
    assert_eq!(came.get(), [Some(7), None]);
}
