//! What the user reads, and how days are written for them: by the system, or by a test.

use std::cell::{Cell, OnceCell, RefCell};
use std::sync::LazyLock;

use aratu_shell::Locale;

use super::{forget, is_written_alike, tag_of_app};
use crate::{clock, written};

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) enum WrittenBy {
    #[default]
    English,
    SystemOfUser,
    SystemFor(String),
}

thread_local! {
    static OF_TEST: RefCell<Option<Locale>> = const { RefCell::new(None) };
    static IS_AT_WORK_FOR_TEST: Cell<bool> = const { Cell::new(false) };
    static READ: RefCell<OnceCell<(Locale, WrittenBy)>> = const { RefCell::new(OnceCell::new()) };
}

// Cargo has the programs of tests in this folder. What they say must not depend on whose computer it is,
// also in a test that opens no app.
static IS_TEST_PROGRAM: LazyLock<bool> = LazyLock::new(|| {
    let program = std::env::current_exe().unwrap_or_default();
    program
        .parent()
        .is_some_and(|folder| folder.ends_with("deps"))
});

fn is_of_test() -> bool {
    let is_test_program = || cfg!(debug_assertions) && *IS_TEST_PROGRAM;
    clock::is_overridden() || IS_AT_WORK_FOR_TEST.get() || is_test_program()
}

pub(crate) fn set_in_test(locale: Locale) {
    OF_TEST.set(Some(locale));
    forget();
}

pub(crate) fn locale_of_test() -> Option<Locale> {
    is_of_test().then(locale_of_user)
}

pub(crate) fn set_for_work(locale: Option<Locale>) {
    IS_AT_WORK_FOR_TEST.set(locale.is_some());
    if OF_TEST.with_borrow(|before| *before != locale) {
        OF_TEST.set(locale);
        forget();
    }
}

pub(crate) fn with_locale<R>(read: impl FnOnce(&Locale) -> R) -> R {
    READ.with_borrow(|known| read(&known.get_or_init(read_locale).0))
}

pub(crate) fn written_by() -> WrittenBy {
    READ.with_borrow(|known| known.get_or_init(read_locale).1.clone())
}

pub(super) fn forget_locale() {
    READ.take();
    written::forget();
}

fn locale_of_user() -> Locale {
    if is_of_test() {
        OF_TEST.with_borrow(Clone::clone).unwrap_or_default()
    } else {
        aratu_shell::locale()
    }
}

pub(super) fn languages_of_user() -> Vec<String> {
    if is_of_test() {
        vec![locale_of_user().tag]
    } else {
        aratu_shell::languages_of_user()
    }
}

// The clock and the week are those of the user in each language.
fn read_locale() -> (Locale, WrittenBy) {
    let of_user = locale_of_user();
    let another = tag_of_app().filter(|tag| !is_written_alike(tag, &of_user.tag));
    let locale = match another {
        Some(tag) => Locale {
            first_weekday: of_user.first_weekday,
            uses_24_hours: of_user.uses_24_hours,
            ..Locale::from(&*tag)
        },
        None if is_of_test() => of_user,
        None => return (of_user, WrittenBy::SystemOfUser),
    };
    let by = match &*locale.tag {
        "en" if is_of_test() => WrittenBy::English,
        tag => WrittenBy::SystemFor(tag.to_owned()),
    };
    (locale, by)
}
