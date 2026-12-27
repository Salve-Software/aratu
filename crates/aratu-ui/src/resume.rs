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
}
