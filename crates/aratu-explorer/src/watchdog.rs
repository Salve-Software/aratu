//! What the thread that uses the app does now, for another to notice that it is stuck, and where the app
//! panicked in it.

use std::backtrace::Backtrace;
use std::cell::RefCell;
use std::panic::{AssertUnwindSafe, PanicHookInfo, catch_unwind, set_hook, take_hook};
use std::sync::{Mutex, MutexGuard, Once, PoisonError};
use std::time::{Duration, Instant};

use crate::finding::Place;
use crate::report::Report;
use crate::screen::is_of_app;
use crate::session::Way;

const LONGEST_STEP: Duration = Duration::from_secs(10);

thread_local! {
    static PANIC: RefCell<Panic> = const { RefCell::new(Panic::Unwatched) };
}

#[derive(Clone, Debug, PartialEq)]
enum Panic {
    Unwatched,
    None,
    At(Option<Place>),
}

#[derive(Debug, Default)]
struct Doing {
    since: Option<Instant>,
    way: Way,
}

#[derive(Debug)]
pub(crate) struct Watchdog {
    pub(crate) longest_step: Duration,
    doing: Mutex<Doing>,
    known: Mutex<Report>,
}

impl Default for Watchdog {
    fn default() -> Self {
        Self::with_longest_step(LONGEST_STEP)
    }
}

impl Watchdog {
    pub(crate) fn with_longest_step(longest_step: Duration) -> Self {
        Self {
            longest_step,
            doing: Mutex::default(),
            known: Mutex::default(),
        }
    }

    pub(crate) fn begin(&self, way: &Way) {
        *lock(&self.doing) = Doing {
            since: Some(Instant::now()),
            way: way.clone(),
        };
    }

    pub(crate) fn end(&self) {
        lock(&self.doing).since = None;
    }

    pub(crate) fn note(&self, report: Report) {
        *lock(&self.known) = report;
    }

    pub(crate) fn is_stuck(&self) -> bool {
        let since = lock(&self.doing).since;
        since.is_some_and(|since| since.elapsed() >= self.longest_step)
    }

    pub(crate) fn last(&self) -> (Report, Way) {
        (lock(&self.known).clone(), lock(&self.doing).way.clone())
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

// Keeps what the app prints of its panics to the other threads.
fn hear_panics() {
    static ONCE: Once = Once::new();
    ONCE.call_once(|| {
        let usual = take_hook();
        set_hook(Box::new(move |panic| {
            let is_watched = PANIC.with_borrow(|before| *before != Panic::Unwatched);
            if is_watched {
                PANIC.set(Panic::At(place_of(panic)));
            } else {
                usual(panic);
            }
        }));
    });
}

fn place_of(panic: &PanicHookInfo<'_>) -> Option<Place> {
    let own = panic.location().map(Place::from);
    if own.as_ref().is_some_and(|place| is_of_app(&place.file)) {
        return own;
    }
    let trace = Backtrace::force_capture().to_string();
    let lines = trace
        .lines()
        .filter_map(|line| line.trim().strip_prefix("at "));
    let mut in_app = lines.filter(|line| is_of_app(line));
    let mut parts = in_app.next()?.rsplitn(3, ':');
    let column = parts.next()?.parse().ok()?;
    let line = parts.next()?.parse().ok()?;
    let file = parts.next()?.trim_start_matches("./").to_owned();
    Some(Place { file, line, column })
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Crash {
    pub(crate) message: String,
    pub(crate) place: Option<Place>,
}

// After one, what this thread holds of the framework is not whole anymore.
pub(crate) fn caught<T>(work: impl FnOnce() -> T) -> Result<T, Crash> {
    hear_panics();
    let around = PANIC.replace(Panic::None);
    let result = catch_unwind(AssertUnwindSafe(work));
    let heard = PANIC.replace(around);
    result.map_err(|panic| {
        let text = panic.downcast_ref::<&str>().map(|text| (*text).to_owned());
        let text = text.or_else(|| panic.downcast_ref::<String>().cloned());
        Crash {
            message: text.unwrap_or_else(|| "nothing".into()),
            place: match heard {
                Panic::At(place) => place,
                Panic::Unwatched | Panic::None => None,
            },
        }
    })
}
