//! Days, numbers and money as the user writes them. The system tells each pattern, name and sign once,
//! and Rust fills them in, as a row of a list that is flung has no time to ask.

pub(crate) mod days;
mod english;
pub(crate) mod numbers;
mod pattern;
pub(crate) mod relative;

use std::cell::RefCell;
use std::rc::Rc;

use rustc_hash::FxHashMap;

#[cfg(feature = "hosted")]
use crate::apps::Kept;
use crate::language::user::{self, WrittenBy};
use crate::tape::fact;
use numbers::NumberStyle;
use pattern::Pattern;
use relative::Unit;

type Names = Rc<[String]>;

#[derive(Default)]
struct Writer {
    by: WrittenBy,
    uses_24_hours: bool,
    years_before: i32,
    patterns: FxHashMap<String, Rc<Pattern>>,
    names: FxHashMap<&'static str, Names>,
    numbers: FxHashMap<String, Rc<NumberStyle>>,
    distances: FxHashMap<(Unit, i32), Rc<str>>,
}

thread_local! {
    static WRITER: RefCell<Option<Writer>> = const { RefCell::new(None) };
}

// Years are counted from the birth of the Buddha there.
const THAI: (&str, i32) = ("th", 543);

fn with<R>(write: impl FnOnce(&mut Writer) -> R) -> R {
    WRITER.with_borrow_mut(|writer| write(writer.get_or_insert_with(Writer::of_user)))
}

#[cfg(feature = "hosted")]
pub(crate) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&WRITER, None);
}

pub(crate) fn forget() {
    WRITER.take();
}

impl Writer {
    fn of_user() -> Self {
        let (language, years) = THAI;
        user::with_locale(|locale| Self {
            by: user::written_by(),
            uses_24_hours: locale.uses_24_hours,
            years_before: if locale.tag.split('-').next() == Some(language) {
                years
            } else {
                0
            },
            ..Self::default()
        })
    }

    // English is written here, for tests and where the system does not tell.
    fn ask<T>(
        &self,
        system: impl FnOnce(Option<&str>) -> Option<T>,
        english: impl FnOnce() -> T,
    ) -> T {
        let told = match &self.by {
            WrittenBy::English => None,
            WrittenBy::SystemOfUser => system(None),
            WrittenBy::SystemFor(tag) => system(Some(tag)),
        };
        told.unwrap_or_else(english)
    }

    fn names(&mut self, part: &'static str) -> Names {
        if let Some(names) = self.names.get(part) {
            return Rc::clone(names);
        }
        let system = |tag: Option<&str>| {
            let names = fact(
                || format!("names of {part}, {tag:?}"),
                || aratu_shell::written::date_names(part, tag),
            )?;
            (names.len() == english::names(part).len()).then_some(names)
        };
        let names: Names = self.ask(system, || english::names(part)).into();
        self.names.insert(part, Rc::clone(&names));
        names
    }
}
