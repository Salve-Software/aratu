//! The phone of a test, which is where the test says.

use std::cell::Cell;

use aratu_ui::{on_test_phone, signal, unowned};

use crate::{Error, Here, Position};

thread_local! {
    static POSITION: Cell<Result<Position, Error>> = const { Cell::new(Err(Error::NotFound)) };
}

#[derive(Default)]
struct Followed(Option<Here>);

/// Moves the phone of a headless app, for tests, as in `set_position(Ok(Position::at(harbor)))`. At
/// first it is `NotFound`.
pub fn set_position(position: Result<Position, Error>) {
    POSITION.set(position);
    if let Some(followed) = on_test_phone(|followed: &mut Followed| followed.0) {
        followed.set(position);
    }
}

pub(crate) fn position() -> Result<Position, Error> {
    POSITION.get()
}

pub(crate) fn follow() -> Here {
    if let Some(known) = on_test_phone(|followed: &mut Followed| followed.0) {
        return known;
    }
    let new = unowned(|| signal(position()));
    on_test_phone(|followed: &mut Followed| followed.0 = Some(new));
    new
}

#[cfg(test)]
mod tests {
    use aratu_system::answer_requests_with;
    use aratu_ui::{AppState, Headless, column, show, signal, spawn, text};

    use super::*;
    use crate::{Accuracy, Permission, Place, find, follow, request_permission};

    const HARBOR: Place = Place::new(-27.5954, -48.5480);
    const LIGHTHOUSE: Place = Place::new(-27.6010, -48.5480);

    fn found() -> Result<Place, Error> {
        let found = signal(Err(Error::NotFound));
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            spawn(async move {
                request_permission().await;
                found.set(find(Accuracy::Exact).await.map(|here| here.place));
            });
            column()
        });
        app.settle();
        found.get()
    }

    #[test]
    fn a_test_says_where_the_phone_is() {
        assert_eq!(found(), Err(Error::NotAllowed), "nobody allows it at first");
        answer_requests_with(Permission::Granted);
        assert_eq!(found(), Err(Error::NotFound));
        set_position(Ok(Position::at(HARBOR)));
        assert_eq!(found(), Ok(HARBOR));
        set_position(Err(Error::TurnedOff));
        assert_eq!(found(), Err(Error::TurnedOff));
    }

    fn told(app: &Headless) -> String {
        app.read()[0].clone()
    }

    #[test]
    fn a_screen_follows_the_phone_once_it_may_and_while_it_is_seen() {
        answer_requests_with(Permission::Granted);
        set_position(Ok(Position::at(HARBOR)));
        let mut app = Headless::new(400.0, 200.0, 1.0, || {
            let here = follow(Accuracy::Exact);
            let ask = || {
                spawn(async {
                    request_permission().await;
                })
            };
            let told = move || match here.get() {
                Ok(here) => format!("{:.0} m", here.place.distance_to(HARBOR)),
                Err(error) => error.to_string(),
            };
            column().padding(60.0).child(text(told).on_tap(ask))
        });
        app.settle();
        assert_eq!(told(&app), "the app may not know the place");
        app.tap("the app may not know the place");
        app.settle();
        assert_eq!(told(&app), "0 m");
        set_position(Ok(Position::at(LIGHTHOUSE)));
        app.settle();
        assert_eq!(told(&app), "621 m");
        app.set_app_state(AppState::Hidden);
        set_position(Ok(Position::at(HARBOR)));
        app.settle();
        assert_eq!(told(&app), "621 m", "nobody looks");
        app.set_app_state(AppState::Active);
        app.settle();
        assert_eq!(told(&app), "0 m");
    }

    #[test]
    fn it_ends_with_the_screen_that_follows() {
        answer_requests_with(Permission::Granted);
        let is_open = signal(true);
        let mut app = Headless::new(400.0, 200.0, 1.0, move || {
            spawn(async {
                request_permission().await;
            });
            let screen = || {
                let here = follow(Accuracy::Rough);
                text(move || {
                    if here.get().is_ok() {
                        "There"
                    } else {
                        "Nowhere"
                    }
                })
            };
            column().child(show(is_open, screen))
        });
        app.settle();
        assert_eq!(app.read(), ["Nowhere"]);
        is_open.set(false);
        app.settle();
        set_position(Ok(Position::at(HARBOR)));
        app.settle();
        assert!(app.read().is_empty());
        is_open.set(true);
        app.settle();
        assert_eq!(app.read(), ["There"]);
    }
}
