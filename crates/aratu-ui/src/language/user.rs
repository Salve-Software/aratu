//! What the user reads, and how days are written for them: by the system, or by a test.

use std::cell::{Cell, OnceCell, RefCell};
use std::path::Path;
use std::sync::LazyLock;

use aratu_shell::Locale;

use super::{forget, is_written_alike, tag_of_app};
#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::tape::{self, fact};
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

static IS_TEST_PROGRAM: LazyLock<bool> = LazyLock::new(|| {
    let program = std::env::current_exe().unwrap_or_default();
    is_built_for_tests(&program)
});

// Cargo has them in `deps`, and since Rust 1.100 in `<hash>/out`, with the hash at the end of their name.
fn is_built_for_tests(program: &Path) -> bool {
    let Some(folder) = program.parent() else {
        return false;
    };
    let name = program.file_stem().unwrap_or_default().to_string_lossy();
    let unit = folder.parent().and_then(Path::file_name);
    let is_of_unit = unit.is_some_and(|hash| name.ends_with(&*hash.to_string_lossy()));
    folder.ends_with("deps") || folder.ends_with("out") && is_of_unit
}

pub(crate) fn is_test_program() -> bool {
    cfg!(debug_assertions) && *IS_TEST_PROGRAM
}

pub(crate) fn is_at_work_for_test() -> bool {
    IS_AT_WORK_FOR_TEST.get()
}

fn is_of_test() -> bool {
    !tape::is_taped() && (clock::is_overridden() || is_at_work_for_test() || is_test_program())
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

#[cfg(feature = "hosted")]
pub(super) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&READ, OnceCell::new());
}

pub(super) fn forget_locale() {
    READ.take();
    written::forget();
}

fn locale_of_user() -> Locale {
    if is_of_test() {
        OF_TEST.with_borrow(Clone::clone).unwrap_or_default()
    } else {
        locale_of_system()
    }
}

fn locale_of_system() -> Locale {
    if !tape::is_taped() {
        return aratu_shell::locale();
    }
    let known = fact(
        || "locale".into(),
        || {
            let locale = aratu_shell::locale();
            let names = (locale.months, locale.weekdays);
            (
                locale.tag,
                names,
                locale.first_weekday,
                locale.uses_24_hours,
            )
        },
    );
    let (tag, (months, weekdays), first_weekday, uses_24_hours) = known;
    Locale {
        tag,
        months,
        weekdays,
        first_weekday,
        uses_24_hours,
    }
}

pub(super) fn languages_of_user() -> Vec<String> {
    if is_of_test() {
        vec![locale_of_user().tag]
    } else {
        fact(|| "languages".into(), aratu_shell::languages_of_user)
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_programs_of_tests_are_told_from_apps() {
        let is_for_tests = |program: &str| is_built_for_tests(Path::new(program));
        assert!(is_for_tests("target/debug/deps/tide-1f74032801b3892c"));
        assert!(is_for_tests(
            "target/debug/build/tide/1f74032801b3892c/out/tide-1f74032801b3892c"
        ));
        assert!(!is_for_tests("target/debug/tide"));
        assert!(!is_for_tests("target/debug/examples/tide"));
        assert!(!is_for_tests(
            "target/debug/build/tide/1f74032801b3892c/out/tide"
        ));
        assert!(!is_for_tests("/Applications/Tide.app/Contents/MacOS/tide"));
    }
}
