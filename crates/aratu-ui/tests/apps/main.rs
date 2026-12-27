//! Several apps on one thread, each with turns of its own.

mod drags;
mod phone;
mod random;
mod thread_locals;

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use aratu_shell::{Appearance, Input, Insets, Pointer, View};
use aratu_ui::{
    AppState, Config, Element, Signal, Stack, after, animate, app_state, appearance, column,
    effect, element_ref, go_back, has_way_back, is_right_to_left, on_back, on_cleanup, on_link,
    row, safe_area, saved, scroll_to, show, signal, spawn, stack, text, unowned, window_size,
};

use phone::{MIDDLE, Phone, VIEW};

fn counter(name: &'static str) -> impl FnOnce() -> Element + 'static {
    move || {
        let count = signal(0);
        column()
            .fill()
            .on_tap(move || count.update(|count| *count += 1))
            .child(text(move || format!("{name} {}", count.get())))
    }
}

#[test]
fn each_screen_shows_and_hears_its_own() {
    let mut phone = Phone::default();
    let [list, editor] = [phone.open(counter("list")), phone.open(counter("editor"))];
    phone.tap(list);
    phone.tap(editor);
    phone.tap(list);
    assert_eq!(phone.read(list), ["list 2"]);
    assert_eq!(phone.read(editor), ["editor 1"]);
    assert_eq!((phone.times_woken(list), phone.times_woken(editor)), (0, 0));
}

#[test]
fn a_signal_of_two_screens_changes_both() {
    let count = signal(0);
    let shown = move || {
        column()
            .fill()
            .on_tap(move || count.update(|count| *count += 1))
            .child(text(count))
            .child(show(move || count.get() > 1, || text("many")))
    };
    let mut phone = Phone::default();
    let [list, editor] = [phone.open(shown), phone.open(shown)];
    for _ in 0..2 {
        phone.tap(editor);
    }
    assert_eq!(phone.times_woken(list), 1, "to show it, and once for all");
    assert_eq!(phone.times_woken(editor), 0);
    phone.input(list, Input::Woken);
    assert_eq!(phone.read(list), ["2, many"]);
    assert_eq!(phone.read(editor), ["2, many"]);
}

#[test]
fn each_screen_has_its_own_size_bars_colors_and_life() {
    let told = || {
        text(|| {
            let ([width, _], Insets { top, .. }) = (window_size(), safe_area());
            format!("{width} {top} {:?} {:?}", appearance(), app_state())
        })
    };
    let view = |width, top, appearance| View {
        width,
        safe_area: Insets::top(top),
        appearance,
        ..VIEW
    };
    let mut phone = Phone::default();
    let whole = phone.open_in(view(390.0, 59.0, Appearance::Dark), Config::default(), told);
    let part = phone.open_in(view(120.0, 0.0, Appearance::Light), Config::default(), told);
    phone.input(whole, Input::AppState(AppState::Hidden));
    assert_eq!(phone.read(part), ["120 0 Light Active"]);
    assert_eq!(phone.read(whole), ["390 59 Dark Hidden"]);
    assert_eq!(phone.times_woken(part), 0, "it is none of its business");
}

#[test]
fn each_screen_has_the_languages_of_its_config() {
    let direction = || text(|| format!("from the right: {}", is_right_to_left()));
    let config = |languages| Config {
        languages,
        ..Config::default()
    };
    let mut phone = Phone::default();
    let arabic = phone.open_in(VIEW, config(&["ar"]), direction);
    let english = phone.open_in(VIEW, config(&["en"]), direction);
    phone.input(arabic, Input::Resize);
    assert_eq!(phone.read(arabic), ["from the right: true"]);
    assert_eq!(phone.read(english), ["from the right: false"]);
    phone.close(english);
    phone.input(arabic, Input::Resize);
    assert_eq!(phone.read(arabic), ["from the right: true"]);
}

#[test]
fn what_one_screen_begins_goes_on_in_its_own_turns() {
    let done = Rc::new(RefCell::new(Vec::new()));
    let note = |what: &'static str| {
        let done = Rc::clone(&done);
        move || done.borrow_mut().push(what)
    };
    let mut phone = Phone::default();
    let (width, later, task) = (signal(0.0), note("timer"), note("task"));
    let first = phone.open(move || {
        let wait = move || {
            animate(width, 1.0, 0.0);
            after(Duration::ZERO, later);
            spawn(async move { task() });
        };
        let wait = RefCell::new(Some(wait));
        let begin = move || wait.take().map(|wait| wait());
        column().fill().on_tap(move || _ = begin())
    });
    let second = phone.open(|| column().fill());
    let ([x, y], pointer) = (MIDDLE, Pointer::Touch(0));
    phone.input_only(first, Input::Down { x, y, pointer });
    phone.input_only(first, Input::Up { x, y, pointer });
    done.borrow_mut().clear();
    width.set_untracked(0.0);
    phone.tap(second);
    phone.input(second, Input::Woken);
    assert_eq!((done.borrow().len(), width.get()), (0, 0.0));
    phone.draw(first);
    assert_eq!(width.get(), 1.0);
    assert!(done.borrow().contains(&"timer"));
}

#[test]
fn going_back_is_for_the_screen_that_asked() {
    let depths = [signal(0), signal(0)];
    let screens = depths.map(|depth| {
        move || {
            let screens = Stack::with_screens(0, [1]);
            effect(move || depth.set(screens.depth()));
            stack(screens, |number| text(format!("screen {number}")))
        }
    });
    let mut phone = Phone::default();
    let [list, _editor] = screens.map(|root| phone.open(root));
    phone.input(list, Input::Back);
    assert_eq!(depths.map(Signal::get), [1, 2]);
}

#[test]
fn an_element_of_one_screen_is_nothing_in_another() {
    let place = element_ref();
    let mut phone = Phone::default();
    let list = phone.open(move || {
        column()
            .fill()
            .child(row().size(10.0, 20.0).reference(place))
    });
    let editor = phone.open(|| column().fill().child(row().size(30.0, 40.0)));
    phone.turn(editor);
    assert_eq!(place.frame(), None);
    scroll_to(signal(0.0), 5.0);
    phone.turn(list);
    assert_eq!(place.frame().map(|frame| frame.h), Some(20.0));
}

struct Guard(Rc<Cell<usize>>);

impl Drop for Guard {
    fn drop(&mut self) {
        self.0.set(self.0.get() + 1);
    }
}

#[test]
fn a_screen_that_closes_lets_go_of_all_that_it_had_and_of_no_more() {
    let dropped = Rc::new(Cell::new(0));
    let shown = |name: &'static str| {
        let guard = || Guard(Rc::clone(&dropped));
        let (in_tree, in_task, in_timer) = (guard(), guard(), guard());
        let (in_back, in_link) = (guard(), guard());
        move || {
            on_cleanup(move || drop(in_tree));
            let kept = saved(name, name.to_owned());
            unowned(|| {
                after(Duration::from_secs(5), move || drop(in_timer));
                on_back(false, move || _ = &in_back);
                on_link(move |_| _ = &in_link);
                spawn(async move {
                    std::future::pending::<()>().await;
                    drop(in_task);
                });
            });
            column().fill().child(text(kept))
        }
    };
    let mut phone = Phone::default();
    let screens = [shown("list"), shown("editor"), shown("photo")].map(|root| phone.open(root));
    let [list, editor, photo] = screens;
    phone.close(editor);
    assert_eq!(dropped.get(), 5);
    assert_eq!(phone.read(photo), ["photo"]);
    phone.close(photo);
    assert_eq!(dropped.get(), 10);
    assert_eq!(phone.read(list), ["list"]);
    let another = phone.open(counter("another"));
    phone.tap(another);
    assert_eq!(phone.read(another), ["another 1"]);
    phone.close(list);
    phone.close(another);
    assert_eq!(dropped.get(), 15);
}

#[test]
fn the_first_screen_has_no_way_back_with_nothing_around_it() {
    let mut phone = Phone::default();
    let only = phone.open(|| {
        let has_way_back = has_way_back();
        let leave = move || _ = go_back();
        column()
            .fill()
            .on_tap(leave)
            .child(text(move || has_way_back.get().to_string()))
    });
    phone.tap(only);
    assert_eq!(phone.read(only), ["false"]);
}
