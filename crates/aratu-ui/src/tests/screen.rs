//! What an app asks of the shell that calls it.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use aratu_shell::driver::Driver;
use aratu_shell::{App, Appearance, Input, Insets, Pointer, Preferences, TracePoint, View, Waker};

use crate::host::{access, testing};
use crate::root::is_opening;
use crate::screen::ScreenApp;
use crate::{
    Curve, Element, Node, Rgba, Transition, after, after_or_at_end, animate, column, element_ref,
    list, on_back, on_cleanup, on_link, prefers_reduced_motion, row, saved, scroll, show, signal,
    spawn, text, timer, unowned,
};

const VIEW: View = View {
    width: 200.0,
    height: 300.0,
    scale: 2.0,
    safe_area: Insets::all(0.0),
    bottom_bar: 0.0,
    appearance: Appearance::Light,
    text_scale: 1.0,
    drawn_ahead: [0.0, 0.0],
};

struct Phone<A> {
    driver: Driver<A>,
    wakes: Arc<AtomicUsize>,
}

fn start(root: impl FnOnce() -> Element + 'static) -> Phone<impl App> {
    start_with(root, || ())
}

fn start_with(
    root: impl FnOnce() -> Element + 'static,
    mut before_frame: impl FnMut() + 'static,
) -> Phone<impl App> {
    let on_frame = move |_| {
        before_frame();
        false
    };
    let app = ScreenApp::new(Box::new(root), None, on_frame);
    let wakes = Arc::new(AtomicUsize::new(0));
    let count = Arc::clone(&wakes);
    let waker = Waker::new(move || {
        count.fetch_add(1, Ordering::Relaxed);
    });
    let mut phone = Phone {
        driver: Driver::new(app, VIEW, waker),
        wakes,
    };
    phone.draw();
    phone
}

impl<A: App> Phone<A> {
    fn draw(&mut self) {
        while self.driver.frame() {}
    }

    fn tap(&mut self, x: f32, y: f32) -> bool {
        let pointer = Pointer::Touch(0);
        self.driver.input(Input::Down { x, y, pointer });
        self.driver.input(Input::Up { x, y, pointer })
    }

    fn times_woken(&self) -> usize {
        self.wakes.swap(0, Ordering::Relaxed)
    }

    fn end(self) -> Arc<AtomicUsize> {
        self.driver.end();
        self.wakes
    }
}

fn read() -> Vec<String> {
    let elements = access::elements().into_iter();
    elements.map(|element| element.label).collect()
}

#[test]
fn an_app_asks_for_a_frame_when_it_changes_and_then_rests() {
    let count = signal(0);
    let mut phone = start(move || {
        let label = text(move || format!("{} taps", count.get()));
        let count_one = move || count.update(|count| *count += 1);
        column().fill().on_tap(count_one).child(label)
    });
    assert!(!phone.driver.input(Input::Woken), "nothing changed");
    assert!(phone.tap(100.0, 100.0));
    assert!(!phone.driver.frame(), "one is enough");
    assert_eq!(read(), ["1 taps"]);
    assert!(!phone.driver.input(Input::Woken));
    assert_eq!(phone.times_woken(), 0);
}

#[test]
fn an_app_is_opening_until_its_first_frame_which_has_rows_too() {
    let (count, told) = (signal(1), Rc::new(RefCell::new(Vec::new())));
    let tell = Rc::clone(&told);
    let mut phone = start(move || {
        tell.borrow_mut().push(is_opening());
        let row = move |_| {
            tell.borrow_mut().push(is_opening());
            row()
        };
        list(count, 50.0, row).fill()
    });
    assert_eq!(*told.borrow(), [true, true]);
    count.set(2);
    phone.driver.input(Input::Woken);
    phone.draw();
    assert_eq!(*told.borrow(), [true, true, false]);
}

#[test]
fn an_app_asks_to_be_called_when_a_timer_is_due() {
    let mut phone = start(|| column().fill());
    assert_eq!(phone.driver.take_next_call(), None);
    let before = Instant::now();
    after(Duration::from_secs(5), || ());
    phone.driver.input(Input::Woken);
    let due = phone.driver.take_next_call().expect("the timer");
    assert!(due >= before + Duration::from_secs(5));
}

#[test]
fn what_changes_at_the_end_of_a_frame_is_drawn_with_it() {
    let (at, is_long, is_cut) = (signal(0.0), signal(true), Rc::new(Cell::new(false)));
    let root = move || {
        let rows = show(move || is_long.get(), || row().height(2_000.0).shrink(0.0));
        let page = scroll().height(300.0).position(at).child(rows);
        let button = show(move || at.get() > 100.0, || text("To the top"));
        column().fill().child(page).child(button)
    };
    let cut = Rc::clone(&is_cut);
    let mut phone = start_with(root, move || is_long.set(!cut.get()));
    at.set(500.0);
    phone.driver.input(Input::Woken);
    phone.draw();
    assert_eq!(read(), ["", "To the top"]);
    is_cut.set(true);
    phone.driver.frame();
    assert_eq!((at.get(), read()), (0.0, vec![]));
}

#[test]
fn what_changes_between_calls_wakes_the_app_once() {
    let count = signal(0);
    let mut phone = start(move || column().fill().child(text(move || count.get().to_string())));
    for shown in 1..3 {
        count.set(shown);
        count.set(shown * 10);
        assert_eq!(phone.times_woken(), 1, "once for both");
        assert!(phone.driver.input(Input::Woken), "it needs a frame");
        phone.draw();
        assert_eq!(read(), [(shown * 10).to_string()]);
    }
    assert_eq!(phone.times_woken(), 0);
}

#[test]
fn whatever_changes_between_calls_wakes_the_app() {
    let (place, width) = (element_ref(), signal(10.0));
    let position = signal(0.0);
    let mut phone = start(move || {
        let bar = row().offset(move || [width.get(), 0.0]).height(10.0);
        let page = scroll()
            .height(100.0)
            .position(position)
            .child(row().height(900.0).shrink(0.0));
        column().fill().reference(place).child(bar).child(page)
    });
    let screen = place.node().expect("it is mounted");
    let added = Node::new(row().size(10.0, 10.0));
    let mut expect_wake = |what: &str, change: &mut dyn FnMut()| {
        phone.draw();
        phone.times_woken();
        change();
        assert_eq!(phone.times_woken(), 1, "{what}");
        phone.driver.input(Input::Woken);
    };
    expect_wake("a node that is added", &mut || screen.append(added));
    expect_wake("a node that is painted", &mut || {
        added.set_background(Rgba::BLACK);
    });
    expect_wake("a scroll", &mut || position.set(50.0));
    expect_wake("an animation", &mut || {
        animate(width, 90.0, 0.01);
    });
    let slow = animate(width, 10.0, (5.0, Curve::LINEAR));
    slow.pause();
    expect_wake("an animation that goes on", &mut || slow.resume());
    slow.finish();
    expect_wake("a timer", &mut || {
        after(Duration::from_secs(5), || ());
    });
    expect_wake("a way back", &mut || on_back(true, || ()));
    expect_wake("a node that is removed", &mut || added.remove());
}

#[test]
fn what_shows_nothing_new_lets_the_app_sleep() {
    let (hidden, place) = (signal(0), element_ref());
    let phone = start(move || {
        let line = text("a line").reference(place);
        column().fill().child(line)
    });
    hidden.set(1);
    assert!(place.frame().is_some());
    assert_eq!(read(), ["a line"]);
    assert_eq!(phone.times_woken(), 0);
    assert!(testing::rests());
}

struct Guard(Rc<Cell<usize>>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn an_app_that_ends_lets_go_of_all_that_it_had() {
    let dropped = Rc::new(Cell::new(0));
    let guard = || Guard(Rc::clone(&dropped));
    let held: Vec<Guard> = (0..6).map(|_| guard()).collect();
    let [in_tree, in_task, in_timer, in_back, in_link, loose] =
        <[Guard; 6]>::try_from(held).ok().expect("six of them");
    let count = signal(0);
    let phone = start(move || {
        on_cleanup(move || drop(in_tree));
        spawn(async move {
            std::future::pending::<()>().await;
            drop(in_task);
        });
        let named = row().size(1.0, 1.0);
        column()
            .fill()
            .child(text(move || count.get().to_string()))
            .child(named.accessibility_label(move || count.get().to_string()))
    });
    assert_eq!(read(), ["0", "0"]);
    unowned(|| {
        after(Duration::from_secs(5), move || drop(in_timer));
        on_back(true, move || {
            let _ = &in_back;
        });
        on_link(move |_| {
            let _ = &in_link;
        });
        spawn(async move {
            std::future::pending::<()>().await;
            drop(loose);
        });
    });
    let wakes = phone.end();
    assert_eq!(dropped.get(), 6);
    assert_eq!(count.readers().map(|readers| readers.len()), Some(0));
    assert_eq!(read(), Vec::<String>::new());
    wakes.store(0, Ordering::Relaxed);
    count.set(1);
    assert_eq!(wakes.load(Ordering::Relaxed), 0, "nobody shows it now");
}

#[test]
fn what_a_crate_leaves_for_later_comes_at_the_end_of_the_app_and_nothing_else() {
    let came = Rc::new(RefCell::new(Vec::new()));
    let note = |what: &'static str| {
        let came = Rc::clone(&came);
        move || came.borrow_mut().push(what)
    };
    let (scope_ends, given_back) = (note("the scope ends"), note("it is given back"));
    let phone = start(move || {
        on_cleanup(scope_ends);
        column()
    });
    after_or_at_end(Duration::ZERO, note("in time"));
    after_or_at_end(Duration::from_secs(10), given_back);
    after_or_at_end(Duration::from_secs(10), note("cancelled")).cancel();
    unowned(|| after(Duration::from_secs(10), note("what a screen left")));
    timer::run_due(Instant::now());
    assert_eq!(*came.borrow(), ["in time"]);
    phone.end();
    let at_the_end = ["in time", "the scope ends", "it is given back"];
    assert_eq!(*came.borrow(), at_the_end);
}

#[test]
fn an_app_starts_where_another_ended() {
    let first = start(|| {
        let name = saved("name", "Ana".to_owned());
        column().fill().child(text(move || name.get()))
    });
    assert_eq!(read(), ["Ana"]);
    first.end();
    let taps = signal(0);
    let mut second = start(move || {
        let name = saved("name", "Rui".to_owned());
        let count = text(move || taps.get().to_string());
        let count_one = move || taps.update(|taps| *taps += 1);
        let screen = column().fill().on_tap(count_one);
        screen.child(text(move || name.get())).child(count)
    });
    assert_eq!(read(), ["Rui, 0"]);
    second.tap(100.0, 100.0);
    second.draw();
    assert_eq!(read(), ["Rui, 1"]);
    assert_eq!(second.driver.take_next_call(), None);
}

#[test]
fn what_is_still_leaving_when_an_app_ends_goes_with_it() {
    let (is_open, dropped) = (signal(true), Rc::new(Cell::new(0)));
    let held = Rc::new(RefCell::new(Some(Guard(Rc::clone(&dropped)))));
    let shade = signal(1.0);
    let mut first = start(move || {
        let panel = show(
            move || is_open.get(),
            move || {
                let guard = held.borrow_mut().take();
                on_cleanup(move || drop(guard));
                let shown = row().size(100.0, 100.0).opacity(move || shade.get());
                shown.transition(Transition::fade())
            },
        );
        column().fill().child(panel)
    });
    is_open.set(false);
    first.driver.input(Input::Woken);
    first.driver.frame();
    assert_eq!(dropped.get(), 0, "it is on its way out");
    first.end();
    assert_eq!(dropped.get(), 1);
    let mut second = start(|| column().fill());
    shade.set(0.5);
    second.driver.input(Input::Woken);
    second.draw();
}

#[test]
fn what_is_drawn_ahead_of_a_finger_goes_on_until_it_rests() {
    let ahead = signal(0.0);
    let mut phone = start(move || {
        let pad = column().fill();
        pad.on_touch(move |touch| ahead.set(touch.ahead[0] - touch.at[0]))
    });
    let (finger, start) = (Pointer::Touch(0), Instant::now());
    let [x, y] = [20.0, 100.0];
    (phone.driver).input(Input::Down {
        x,
        y,
        pointer: finger,
    });
    let millis = |millis: u64| start + Duration::from_millis(millis);
    let frame_seen = |phone: &mut Phone<_>, moved: Option<u64>, seen: u64| {
        phone.driver.set_seen_at(Some(millis(seen)));
        if let Some(moved) = moved {
            let at = [x + moved as f32, y];
            let time = millis(moved);
            phone.driver.trace(finger, &[TracePoint { at, time }]);
        }
        (phone.driver.frame(), ahead.get().round())
    };
    for moved in [8, 16, 24] {
        frame_seen(&mut phone, Some(moved), moved + 12);
    }
    assert_eq!(frame_seen(&mut phone, Some(32), 44), (true, 10.0));
    assert_eq!(frame_seen(&mut phone, None, 52), (true, 17.0));
    assert_eq!(frame_seen(&mut phone, None, 60), (false, 0.0));
}

#[test]
fn an_app_hears_what_its_user_set_before_it_opens_and_while_it_runs() {
    let calm = Preferences {
        reduced_motion: true,
        ..Preferences::NONE
    };
    let words = || {
        if prefers_reduced_motion() {
            "calm"
        } else {
            "usual"
        }
    };
    let heard = signal(Vec::new());
    let root = move || {
        heard.update(|heard| heard.push(words()));
        text(words)
    };
    let mut app = ScreenApp::new(Box::new(root), None, |_| false);
    app.set_preferences(calm);
    let mut driver = Driver::new(app, VIEW, Waker::new(|| ()));
    assert_eq!((heard.get(), read()), (vec!["calm"], vec!["calm".into()]));

    driver.set_preferences(Preferences::NONE);
    assert_eq!((heard.get(), read()), (vec!["calm"], vec!["usual".into()]));
    assert!(!driver.frame(), "one is enough");
    driver.set_preferences(Preferences::NONE);
    assert!(!driver.input(Input::Woken), "nothing changed");
}
