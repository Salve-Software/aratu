//! An iPhone does not tell how an app ended. A file is there while the app is in front, so that one that is found at the
//! next start is of an app that ended without a word.

use std::ffi::c_int;
use std::path::Path;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;
use std::{fs, process};

use aratu_ui::{AppState, Moment, app_state, background, effect, spawn, unowned};

use super::facts::{facts, update, with_update};
use super::{Crash, now, without_a_panic};

const FILE: &str = "in-front.txt";
const SAME: Duration = Duration::from_mins(1);

unsafe extern "C" {
    fn clock_gettime(clock: c_int, time: *mut [i64; 2]) -> c_int;
}

static IS_IN_FRONT: AtomicBool = AtomicBool::new(false);
static WRITING: Mutex<()> = Mutex::new(());

struct Mark {
    at: Moment,
    phone_started: Moment,
    version: String,
    system: String,
    process: u32,
    update: Option<u32>,
}

impl Mark {
    fn of_now() -> Self {
        let (at, facts) = (now(), facts());
        Self {
            at,
            phone_started: at - time_since_the_phone_started(),
            version: facts.version.clone(),
            system: facts.system.clone(),
            process: process::id(),
            update: update(),
        }
    }

    fn to_lines(&self) -> String {
        let [at, started] = [self.at, self.phone_started].map(Moment::unix_millis);
        let (process, version, system) = (self.process, &self.version, &self.system);
        let update = self.update.map(|number| number.to_string());
        let update = update.unwrap_or_default();
        format!("{at}\n{started}\n{process}\n{version}\n{system}\n{update}")
    }

    fn from_lines(lines: &str) -> Option<Self> {
        let mut lines = lines.lines();
        let mut moment = || Some(Moment::from_unix_millis(lines.next()?.parse().ok()?));
        let (at, phone_started) = (moment()?, moment()?);
        Some(Self {
            at,
            phone_started,
            process: lines.next()?.parse().ok()?,
            version: lines.next()?.to_owned(),
            system: lines.next()?.to_owned(),
            update: lines.next().and_then(|number| number.parse().ok()),
        })
    }

    // Also an update ends an app that is in front, and so does a phone without power.
    fn is_of_a_crash(&self, now: &Self) -> bool {
        let started = [self.phone_started, now.phone_started];
        let apart = (started[0] - started[1]).max(started[1] - started[0]);
        let is_same_app = self.version == now.version && self.system == now.system;
        self.process != now.process && is_same_app && apart < SAME
    }
}

pub(super) fn take(folder: &Path) -> Option<Crash> {
    let file = folder.join(FILE);
    let found = fs::read_to_string(&file).ok()?;
    let _ = fs::remove_file(&file);
    let mark = Mark::from_lines(&found)?;
    let is_crash = mark.is_of_a_crash(&Mark::of_now());
    let said = "it was in front, and ended without a word";
    let version = with_update(&mark.version, mark.update);
    is_crash.then(|| without_a_panic(mark.at, version, mark.system, said))
}

// Whoever develops an app ends it all the time.
#[cfg(target_os = "ios")]
pub(super) fn follow_if_published(folder: &Path) {
    if !cfg!(debug_assertions) {
        follow(folder);
    }
}

fn follow(folder: &Path) {
    let file = folder.join(FILE);
    let follow = move || {
        let state = app_state();
        IS_IN_FRONT.store(state == AppState::Active, Ordering::Relaxed);
        if state == AppState::Hidden {
            return settle(&file);
        }
        let file = file.clone();
        unowned(|| spawn(async move { background(move || settle(&file)).await }));
    };
    unowned(|| effect(follow));
}

fn settle(file: &Path) {
    let _one_at_a_time = WRITING.lock().unwrap_or_else(PoisonError::into_inner);
    let _ = if IS_IN_FRONT.load(Ordering::Relaxed) {
        fs::write(file, Mark::of_now().to_lines())
    } else {
        fs::remove_file(file)
    };
}

fn time_since_the_phone_started() -> Duration {
    const CLOCK_MONOTONIC_RAW: c_int = 4;
    let mut time = [0; 2];
    // SAFETY: the time has a place, and is two numbers of this size on all systems of Apple.
    unsafe { clock_gettime(CLOCK_MONOTONIC_RAW, &raw mut time) };
    Duration::from_secs(time[0].unsigned_abs())
}

#[cfg(test)]
mod tests {
    use aratu_ui::{Headless, text};

    use super::*;

    fn mark() -> Mark {
        Mark {
            process: 0,
            ..Mark::of_now()
        }
    }

    #[test]
    fn a_mark_that_is_left_is_of_an_app_that_ended_without_a_word() {
        let (left, now) = (mark(), Mark::of_now());
        assert!(left.is_of_a_crash(&now));
        assert!(!now.is_of_a_crash(&now), "it is the app that runs");
    }

    #[test]
    fn an_update_and_a_phone_that_started_again_end_an_app_too() {
        let (left, mut now) = (mark(), Mark::of_now());
        now.phone_started = now.phone_started + Duration::from_hours(1);
        assert!(!left.is_of_a_crash(&now), "the phone was off");
        let updates: [fn(&mut Mark) -> &mut String; 2] =
            [|it| &mut it.version, |it| &mut it.system];
        for updated in updates {
            let mut now = Mark::of_now();
            updated(&mut now).push_str(".1");
            assert!(!left.is_of_a_crash(&now));
        }
    }

    #[test]
    fn it_is_there_only_while_the_app_is_in_front() {
        let folder = std::env::temp_dir().join(format!("aratu-mark-{}", process::id()));
        fs::create_dir_all(&folder).expect("a folder");
        let (file, followed) = (folder.join(FILE), folder.clone());
        let mut app = Headless::new(100.0, 100.0, 1.0, move || {
            follow(&followed);
            text("App")
        });
        for state in [
            AppState::Active,
            AppState::Inactive,
            AppState::Active,
            AppState::Hidden,
            AppState::Active,
        ] {
            app.set_app_state(state);
            app.settle();
            assert_eq!(file.exists(), state == AppState::Active, "{state:?}");
        }
        assert_eq!(take(&folder), None, "it is the app that runs");
        for update in [None, Some(3)] {
            let left = Mark { update, ..mark() };
            fs::write(&file, left.to_lines()).expect("a file");
            let crash = take(&folder).expect("a crash");
            assert_eq!((crash.place, crash.after), (None, None));
            assert_eq!(crash.version, with_update(&facts().version, update));
            assert_eq!(take(&folder), None, "it is told once");
        }
        fs::remove_dir(&folder).expect("an empty folder");
    }
}
