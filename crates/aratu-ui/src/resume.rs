//! What an app does when it comes back.

use aratu_reactive::{Ignorable, effect, unowned, untrack};

use crate::{AppState, app_state};

/// Calls `go` each time the app comes back after it was out of sight, as to ask a server again. Not as
/// it opens, and not if something of the system was only over it.
pub fn on_resume<R: Ignorable>(mut go: impl FnMut() -> R + 'static) {
    let mut was_hidden = false;
    effect(move || match app_state() {
        AppState::Hidden => was_hidden = true,
        AppState::Active if std::mem::take(&mut was_hidden) => {
            untrack(|| unowned(|| drop(go())));
        }
        _ => {}
    });
}

/// Calls `go` each time the app is active again, also if it was in sight all the time, for what its
/// user changes in the settings. Not as it opens.
#[doc(hidden)]
pub fn on_active_again<R: Ignorable>(mut go: impl FnMut() -> R + 'static) {
    let mut opens = true;
    effect(move || match app_state() {
        AppState::Active if !std::mem::replace(&mut opens, false) => {
            untrack(|| unowned(|| drop(go())));
        }
        AppState::Hidden => opens = false,
        AppState::Active | AppState::Inactive => {}
    });
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;
    use crate::{Headless, column, signal, sleep, spawn};

    #[test]
    fn it_is_called_as_the_app_comes_back_and_what_it_begins_goes_on() {
        let (asked, answered) = (signal(0), signal(0));
        let ask = move || {
            asked.update(|asked| *asked += 1);
            spawn(async move {
                sleep(Duration::from_secs(1)).await;
                answered.update(|answered| *answered += 1);
            });
        };
        let mut app = Headless::new(300.0, 600.0, 1.0, move || {
            on_resume(ask);
            column()
        });
        app.set_app_state(AppState::Inactive);
        app.set_app_state(AppState::Active);
        assert_eq!(asked.get(), 0, "it was in sight all the time");

        for state in [
            AppState::Inactive,
            AppState::Hidden,
            AppState::Inactive,
            AppState::Active,
        ] {
            app.set_app_state(state);
        }
        assert_eq!(asked.get(), 1);
        app.set_app_state(AppState::Inactive);
        app.advance(2.0);
        assert_eq!(answered.get(), 1);
    }

    #[test]
    fn a_setting_is_read_again_as_the_app_is_active_again_and_not_as_it_opens() {
        let read = signal(0);
        let count = move || read.update(|read| *read += 1);
        let mut app = Headless::new(300.0, 600.0, 1.0, move || {
            on_active_again(count);
            column().on_tap(move || on_active_again(count))
        });
        assert_eq!(read.get(), 0, "the app opens");
        app.set_app_state(AppState::Inactive);
        app.set_app_state(AppState::Active);
        assert_eq!(read.get(), 1, "its user was beside it");
        app.set_app_state(AppState::Inactive);
        app.set_app_state(AppState::Hidden);
        assert_eq!(read.get(), 1);
        app.set_app_state(AppState::Active);
        assert_eq!(read.get(), 2);
    }

    #[test]
    fn a_setting_first_read_out_of_sight_is_read_again() {
        let read = signal(0);
        let mut app = Headless::new(300.0, 600.0, 1.0, column);
        app.set_app_state(AppState::Hidden);
        unowned(|| on_active_again(move || read.update(|read| *read += 1)));
        app.set_app_state(AppState::Inactive);
        assert_eq!(read.get(), 0);
        app.set_app_state(AppState::Active);
        assert_eq!(read.get(), 1);
    }
}
