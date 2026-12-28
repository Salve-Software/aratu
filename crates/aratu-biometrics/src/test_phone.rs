//! The phone of a test, which knows its owner by what the test says.

use std::cell::{Cell, RefCell};
use std::rc::Rc;

use aratu_ui::app_state;

use crate::{Error, Method};

type Owner = Rc<dyn Fn(&str) -> Result<(), Error>>;

thread_local! {
    static OWNER: RefCell<Option<Owner>> = const { RefCell::new(None) };
    static METHOD: Cell<Method> = const { Cell::new(Method::Face) };
}

/// Answers for the user of a headless app, for tests: gets the reason. Without it the user leaves.
pub fn authenticate_with(answer: impl Fn(&str) -> Result<(), Error> + 'static) {
    OWNER.set(Some(Rc::new(answer)));
}

/// Sets what the phone of a headless app asks for, for tests: `Face` at first. The app sees it when it
/// comes back to the front.
pub fn set_method(method: Method) {
    METHOD.set(method);
}

pub(crate) fn method() -> Method {
    app_state();
    METHOD.get()
}

pub(crate) fn ask(reason: &str, does_code_count: bool) -> Result<(), Error> {
    match METHOD.get() {
        Method::Nothing => return Err(Error::NotSetUp),
        Method::Code if !does_code_count => return Err(Error::NotSetUp),
        _ => {}
    }
    let owner = OWNER.with_borrow(Clone::clone);
    owner.map_or(Err(Error::Canceled), |answer| answer(reason))
}

#[cfg(test)]
mod tests {
    use aratu_ui::{AppState, Headless, column, signal, spawn, text};

    use super::*;
    use crate::{authenticate, authenticate_without_code};

    fn answers() -> [Result<(), Error>; 2] {
        let answers = signal([Ok(()); 2]);
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            spawn(async move {
                let first = authenticate("See your cards").await;
                answers.set([first, authenticate_without_code("See your cards").await]);
            });
            column()
        });
        app.settle();
        answers.get()
    }

    #[test]
    fn a_test_answers_for_the_user() {
        assert_eq!(answers(), [Err(Error::Canceled); 2], "nobody answers");
        authenticate_with(|reason| {
            assert_eq!(reason, "See your cards");
            Ok(())
        });
        assert_eq!(answers(), [Ok(()); 2]);
        authenticate_with(|_| Err(Error::Failed));
        assert_eq!(answers(), [Err(Error::Failed); 2]);
    }

    #[test]
    fn a_phone_without_a_code_knows_nobody() {
        authenticate_with(|_| Ok(()));
        set_method(Method::Code);
        assert_eq!(answers(), [Ok(()), Err(Error::NotSetUp)]);
        set_method(Method::Nothing);
        assert_eq!(answers(), [Err(Error::NotSetUp); 2]);
    }

    #[test]
    fn a_method_from_the_settings_is_there_as_the_app_comes_back() {
        let mut app = Headless::new(400.0, 100.0, 1.0, || {
            text(|| format!("{:?}", crate::method()))
        });
        assert_eq!(app.read(), ["Face"]);
        set_method(Method::Nothing);
        app.set_app_state(AppState::Hidden);
        app.set_app_state(AppState::Active);
        assert_eq!(app.read(), ["Nothing"]);
    }

    #[test]
    #[should_panic(expected = "`reason` cannot be empty")]
    fn the_user_is_told_why() {
        let mut app = Headless::new(100.0, 100.0, 1.0, || {
            spawn(async {
                let _ = authenticate(" ").await;
            });
            column()
        });
        app.settle();
    }
}
