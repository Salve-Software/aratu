//! A screen that does not turn off by itself.

use aratu_ui::{AppState, Headless, Held, IntoProp, app_state, hold_while};

use crate::platform;

thread_local! {
    static AWAKE: Held = const { Held::new(set) };
}

/// Keeps the screen on while `when` is true: `keep_awake(true)` for a recipe or a map, and
/// `keep_awake(is_playing)` for a player. It ends with the screen or the element that calls it.
#[track_caller]
pub fn keep_awake<Kind>(when: impl IntoProp<bool, Kind>) {
    let when = when.into_reader();
    let is_wanted = move || when() && app_state() != AppState::Hidden;
    hold_while(&AWAKE, "keep_awake", Box::new(is_wanted));
}

/// Returns whether a headless app keeps the screen on, for tests.
pub fn is_kept_awake() -> bool {
    AWAKE.with(Held::is_on)
}

fn set(is_on: bool) {
    if !Headless::is_running() {
        platform::keep_awake(is_on);
    }
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Config, column, show, signal, text};

    use super::*;

    #[test]
    fn the_screen_stays_on_while_something_plays() {
        let is_playing = signal(false);
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            keep_awake(is_playing);
            text("Player").on_tap(move || is_playing.update(|is| *is = !*is))
        });
        assert!(!is_kept_awake());
        app.tap("Player");
        assert!(is_kept_awake());
        app.tap("Player");
        assert!(!is_kept_awake());
    }

    #[test]
    fn it_turns_off_again_once_all_that_asked_are_gone() {
        let open = [signal(true), signal(true)];
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            let recipe = || {
                keep_awake(true);
                text("Recipe")
            };
            column().children(open.map(|is_open| show(is_open, recipe)))
        });
        for (is_open, stays_on) in open.into_iter().zip([true, false]) {
            assert!(is_kept_awake());
            is_open.set(false);
            app.settle();
            assert_eq!(is_kept_awake(), stays_on);
        }
    }

    #[test]
    fn a_window_out_of_sight_lets_the_screen_go_off() {
        let mut app = Headless::new(100.0, 100.0, 1.0, || {
            keep_awake(true);
            text("Recipe")
        });
        for (state, stays_on) in [
            (AppState::Inactive, true),
            (AppState::Hidden, false),
            (AppState::Active, true),
        ] {
            app.set_app_state(state);
            assert_eq!(is_kept_awake(), stays_on, "{state:?}");
        }
    }

    #[test]
    fn an_app_that_opens_again_asks_again() {
        let is_cooking = signal(true);
        let run = move || {
            aratu_ui::run(Config::default(), move || {
                keep_awake(is_cooking);
                text("Recipe")
            })
        };
        let mut app = Headless::launch(run);
        app.relaunch(run);
        assert!(is_kept_awake());
        is_cooking.set(false);
        app.relaunch(run);
        assert!(!is_kept_awake());
        is_cooking.set(true);
        app.settle();
        assert!(is_kept_awake());
        drop(app);
        assert!(!is_kept_awake(), "another test begins anew");
    }

    #[cfg(debug_assertions)]
    #[test]
    #[should_panic(expected = "`keep_awake` was called in a handler")]
    fn a_tap_cannot_leave_the_screen_on_for_good() {
        let play = || text("Play").on_tap(|| keep_awake(true));
        Headless::new(100.0, 100.0, 1.0, play).tap("Play");
    }
}
