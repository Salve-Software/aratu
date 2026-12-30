//! What waits until the app stands still, so as not to disturb what moves or comes.

use std::cell::RefCell;
use std::time::Duration;

use aratu_reactive::untrack;
use aratu_shell::AppState;

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::host::{environment, gestures, rest};
use crate::timer::Timer;
use crate::{
    ReplySender, animation, app_state, background, bars, clock, fact_of_now, reply, timer, unseen,
};

const STILL_FOR: Duration = Duration::from_millis(300);
// The system has work of its own in the first seconds, which waits while a library is loaded.
const ACTIVE_FOR: Duration = Duration::from_secs(2);
const SOON: Duration = Duration::from_secs(2);
const LONGEST: Duration = Duration::from_secs(10);

#[derive(Default)]
struct Watch {
    waiting: Vec<ReplySender<()>>,
    looks: u32,
    was_still: bool,
    next: Option<Timer>,
}

thread_local! {
    static WATCH: RefCell<Watch> = RefCell::default();
}

/// Waits until the app has been active for 2 seconds, nothing moves or is on its way, and nobody writes. It is
/// for what can wait, as numbers of use. After 10 seconds it only waits for who writes to pause for 2.
pub async fn settled() {
    if unseen::is_unseen() {
        return;
    }
    let (sender, is_settled) = reply();
    let is_watched = WATCH.with_borrow_mut(|watch| {
        watch.waiting.push(sender);
        watch.next.is_some_and(Timer::is_waiting)
    });
    if !is_watched {
        look_later();
    }
    is_settled.await;
}

fn look_later() {
    let next = timer::at(clock::now() + STILL_FOR, look);
    WATCH.with_borrow_mut(|watch| watch.next = Some(next));
}

// A call that was due at the same time may only be about to change something, so it looks twice.
fn look() {
    let is_seen = untrack(app_state) != AppState::Hidden;
    let is_still = fact_of_now("stands still", stands_still);
    let (was_still, is_late) = WATCH.with_borrow_mut(|watch| {
        watch.looks += u32::from(is_seen);
        let was_still = std::mem::replace(&mut watch.was_still, is_still);
        (was_still, STILL_FOR * watch.looks >= LONGEST)
    });
    if was_still && is_still || is_late && fact_of_now("nobody writes", nobody_writes) {
        tell();
    } else {
        look_later();
    }
}

fn nobody_writes() -> bool {
    rest::edited_at().is_none_or(|at| clock::now() >= at + SOON)
}

fn stands_still() -> bool {
    let now = clock::now();
    let is_for = |least| move |since| now.saturating_duration_since(since) >= least;
    let is_active = environment::active_since().is_some_and(is_for(ACTIVE_FOR));
    let is_as_it_was = bars::changed_at().is_none_or(is_for(STILL_FOR));
    let moves = animation::is_any_ending() || !rest::is_calm() || gestures::is_any_finger_down();
    let writes = rest::edited_at().is_some();
    let comes = background::is_any_pending() || timer::next().is_some_and(|at| at < now + SOON);
    is_active && is_as_it_was && !moves && !writes && !comes
}

pub(crate) fn tell() -> bool {
    let Watch { waiting, next, .. } = WATCH.take();
    if let Some(next) = next {
        next.cancel();
    }
    let is_any_waiting = !waiting.is_empty();
    for sender in waiting {
        sender.send(());
    }
    is_any_waiting
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&WATCH, Watch::default());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::unseen::run_unseen;
    use crate::{
        Config, Headless, Signal, after, animate, column, run, signal, sleep, spawn, text,
        text_input,
    };

    fn settles_at(begin: impl FnOnce() + 'static) -> f64 {
        let is_told = signal(false);
        let mut app = Headless::new(300.0, 600.0, 1.0, move || {
            begin();
            tell_when_settled(is_told);
            text("Tide")
        });
        time_until(&mut app, is_told)
    }

    fn tell_when_settled(is_told: Signal<bool>) {
        spawn(async move {
            settled().await;
            is_told.set(true);
        });
    }

    fn time_until(app: &mut Headless, is_told: Signal<bool>) -> f64 {
        let tenths = (1..=200).find(|_| {
            app.advance(0.1);
            is_told.get_untracked()
        });
        f64::from(tenths.expect("an end in 20 seconds")) / 10.0
    }

    fn in_seconds(seconds: u64) -> Duration {
        Duration::from_secs(seconds)
    }

    #[test]
    fn it_waits_for_what_moves_and_for_what_is_about_to_come() {
        assert_eq!(settles_at(|| ()), 2.4);
        let moves = || {
            animate(signal(0.0), 1.0, 3.0);
        };
        assert_eq!(settles_at(moves), 3.6);
        let after_seconds = |seconds| {
            move || {
                after(in_seconds(seconds), || ());
            }
        };
        assert_eq!(settles_at(after_seconds(4)), 4.5, "a first screen");
        assert_eq!(settles_at(after_seconds(6)), 2.4, "not for later");
    }

    #[test]
    fn it_waits_ten_seconds_for_an_app_that_is_never_still() {
        let clock = || {
            spawn(async {
                loop {
                    sleep(in_seconds(1)).await;
                }
            });
        };
        assert_eq!(settles_at(clock), 10.2);
    }

    #[test]
    fn it_waits_for_who_writes_and_after_ten_seconds_for_a_pause() {
        let writes = |seconds: u32| {
            let (is_told, is_writing) = (signal(false), signal(true));
            let mut app = Headless::new(300.0, 600.0, 1.0, move || {
                tell_when_settled(is_told);
                text_input(signal(String::new())).focused(is_writing)
            });
            for _ in 0..seconds {
                app.advance(1.0);
                app.type_text("a");
                assert!(!is_told.get_untracked());
            }
            (app, is_told, is_writing)
        };
        let (mut app, is_told, is_writing) = writes(4);
        is_writing.set(false);
        assert_eq!(time_until(&mut app, is_told), 0.5);
        let (mut app, is_told, _) = writes(20);
        assert_eq!(time_until(&mut app, is_told), 2.2);
        let (mut app, is_told, _) = writes(1);
        assert_eq!(time_until(&mut app, is_told), 9.2);
    }

    #[test]
    fn it_waits_for_a_finger_and_for_a_user_who_is_elsewhere() {
        let is_told = signal(false);
        let mut app = Headless::new(300.0, 600.0, 1.0, move || {
            tell_when_settled(is_told);
            column().fill()
        });
        app.press([100.0, 100.0]);
        app.advance(4.0);
        assert!(!is_told.get());
        app.lift();
        app.set_app_state(AppState::Inactive);
        app.set_app_state(AppState::Hidden);
        app.advance(60.0);
        assert!(!is_told.get());
        app.set_app_state(AppState::Active);
        assert_eq!(time_until(&mut app, is_told), 2.3);
    }

    #[test]
    fn a_test_that_settles_has_what_waits_for_it() {
        let order = signal(Vec::new());
        let note = move |what: &'static str| order.update(|all| all.push(what));
        let wait = move |what| {
            spawn(async move {
                settled().await;
                note(what);
            })
        };
        let mut app = Headless::launch(move || {
            run(Config::default(), move || {
                let _ = [wait("one"), wait("another")];
                note("described");
                text("Hello").on_tap(move || wait("tapped"))
            })
        });
        assert_eq!(order.get_untracked(), ["described"]);
        app.settle();
        assert_eq!(order.get_untracked(), ["described", "one", "another"]);
        app.tap("Hello");
        app.settle();
        assert_eq!(order.with(Vec::len), 4);
    }

    #[test]
    fn work_that_nobody_sees_does_not_wait() {
        let work = || Some(settled());
        assert!(run_unseen(|| (), work, in_seconds(1)));
    }
}
