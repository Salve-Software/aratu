//! What broke the app, kept for its next start, where whoever makes the app is told of it.

#[cfg(any(target_vendor = "apple", target_os = "android"))]
mod calls;
#[cfg(target_os = "android")]
mod exits;
mod facts;
#[cfg(target_os = "android")]
mod java;
#[cfg(any(target_os = "ios", all(test, target_vendor = "apple")))]
mod mark;

#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
use std::backtrace::Backtrace;
use std::fmt;
use std::fs;
use std::future::{Future, poll_fn};
use std::panic::{self, PanicHookInfo};
use std::path::{Path, PathBuf};
use std::pin::pin;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, PoisonError};
use std::thread;
use std::time::{Duration, Instant, UNIX_EPOCH};

use aratu_ui::{
    Headless, Moment, background_outside, do_before_opening, fact, is_played, is_unseen,
    on_test_phone, spawn, unowned,
};
use serde::{Deserialize, Serialize};

use crate::local_directory;
use facts::{Facts, facts, update, with_update};

const FILE: &str = "crash.txt";
const LINES: usize = 7;
const MOST_TRIES: u32 = 3;
const SOON: Duration = Duration::from_secs(5);
const LONGEST_WAIT: Duration = Duration::from_secs(3);

static OPENED: Mutex<Option<Instant>> = Mutex::new(None);
static IS_TELLING: AtomicBool = AtomicBool::new(false);

/// What broke the app. Nothing of its user is in it, so `crash.to_string()` can go to a server, and
/// `aratu symbolicate` puts the names of the functions into that text.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Crash {
    pub at: Moment,
    /// How long the app was open until then, if it is known.
    pub after: Option<Duration>,
    /// The version of the app that broke, its build, and the update that it ran with if it had one, such as
    /// `1.4.0 (37), update 3`.
    pub version: String,
    /// Such as `Android 17`.
    pub system: String,
    /// The file and the line of a panic. Without one, something else ended the app, as the code of an SDK can.
    pub place: Option<String>,
    /// What the code or the system says of it. It is `None` if it has values in it, as they can be of the user.
    pub said: Option<String>,
    /// The calls that led to a panic, by their addresses.
    pub calls: String,
}

impl fmt::Display for Crash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} on {}, {}", self.version, self.system, self.at)?;
        if let Some(after) = self.after {
            write!(f, ", {:.1} s after it opened", after.as_secs_f32())?;
        }
        match &self.place {
            Some(place) => write!(f, "\npanicked at {place}")?,
            None => write!(f, "\nended without a panic")?,
        }
        if let Some(said) = &self.said {
            write!(f, ": {said}")?;
        }
        write!(f, "\n{}", self.calls)
    }
}

/// Gives `tell` what broke the app the last time, at each start until it returns `true`, as when a server has it. It
/// belongs in `run`, before `aratu::run`: an app that broke as it opened waits there for `tell`, for 3 s at most.
pub fn on_crash<F>(tell: impl FnOnce(Crash) -> F + 'static)
where
    F: Future<Output = bool> + 'static,
{
    if Headless::is_asked() {
        return tell_in_test(tell);
    }
    let folder = local_directory();
    if !is_played() {
        let opened = (!is_unseen()).then(Instant::now);
        *OPENED.lock().unwrap_or_else(PoisonError::into_inner) = opened;
        keep_panics(&folder);
    }
    let is_first = is_first_start_of_this_process();
    if !is_unseen() {
        tell_from(folder, is_first, tell);
    } else if is_first && !folder.join(FILE).exists() {
        let _is_for_the_next_start = find_what_ended_it(&folder);
    }
}

// The system tells of the last process, and an app can open again in the same one.
fn is_first_start_of_this_process() -> bool {
    static HAS_STARTED: AtomicBool = AtomicBool::new(false);
    !HAS_STARTED.swap(true, Ordering::Relaxed)
}

// A few lines take less code to read than JSON.
impl Crash {
    fn to_lines(&self) -> String {
        let after = self.after.map(|after| after.as_millis().to_string());
        let said = self.said.as_ref().map(|said| said.replace('\n', " "));
        let lines: [String; LINES] = [
            self.at.unix_millis().to_string(),
            after.unwrap_or_default(),
            self.version.clone(),
            self.system.clone(),
            self.place.clone().unwrap_or_default(),
            said.unwrap_or_default(),
            self.calls.clone(),
        ];
        lines.join("\n")
    }

    fn from_lines(lines: &str) -> Option<Self> {
        let mut lines = lines.splitn(LINES, '\n').map(ToOwned::to_owned);
        let mut line = || lines.next();
        let is_there = |line: &String| !line.is_empty();
        Some(Self {
            at: Moment::from_unix_millis(line()?.parse().ok()?),
            after: line()?.parse().ok().map(Duration::from_millis),
            version: line()?,
            system: line()?,
            place: Some(line()?).filter(is_there),
            said: Some(line()?).filter(is_there),
            calls: line()?,
        })
    }
}

fn tell_from<F: Future<Output = bool> + 'static>(
    folder: PathBuf,
    is_first: bool,
    tell: impl FnOnce(Crash) -> F + 'static,
) {
    let file = folder.join(FILE);
    let kept = fact(|| "what broke the app".into(), || take(&file));
    let is_known = kept.is_some() || !is_first;
    let (kept, is_new) = kept.unwrap_or_default();
    let after = Crash::from_lines(&kept).and_then(|crash| crash.after);
    let is_awaited = is_new && after.is_some_and(|after| after < SOON);
    let work = async move {
        let lines = if is_known {
            kept
        } else {
            let folder = folder.clone();
            let find = move || find_what_ended_it(&folder);
            let ended = background_outside("what ended the app", find);
            ended.await.flatten().unwrap_or_default()
        };
        #[cfg(target_os = "ios")]
        mark::follow_if_published(&folder);
        if let Some(crash) = Crash::from_lines(&lines) {
            if noting_that_it_tells(async { tell(crash).await }).await {
                let _ = fs::remove_file(&file);
            } else {
                keep(&file, 1, &lines);
            }
        }
    };
    if is_awaited {
        IS_TELLING.store(true, Ordering::Relaxed);
        do_before_opening(work, LONGEST_WAIT);
        IS_TELLING.store(false, Ordering::Relaxed);
    } else {
        unowned(|| spawn(work));
    }
}

async fn noting_that_it_tells<T>(tell: impl Future<Output = T>) -> T {
    let mut tell = pin!(tell);
    poll_fn(|cx| {
        let before = IS_TELLING.swap(true, Ordering::Relaxed);
        let told = tell.as_mut().poll(cx);
        IS_TELLING.store(before, Ordering::Relaxed);
        told
    })
    .await
}

// An app that goes on with an update can have put a hook of its own in the place of this one.
fn keep_panics(folder: &Path) {
    static KEPT_WITH: Mutex<Option<Option<u32>>> = Mutex::new(None);
    let now = update();
    let mut kept_with = KEPT_WITH.lock().unwrap_or_else(PoisonError::into_inner);
    if kept_with.replace(now) == Some(now) {
        return;
    }
    let ask = thread::Builder::new().name("aratu-facts".into());
    let _ = ask.spawn(|| {
        facts();
        #[cfg(all(target_os = "android", feature = "updates"))]
        if let Some(number) = update() {
            exits::note_update(number);
        }
    });
    let (file, before) = (folder.join(FILE), panic::take_hook());
    panic::set_hook(Box::new(move |told| {
        keep(&file, tries_until_now(), &crash_of(told).to_lines());
        before(told);
    }));
}

// An app that breaks as it tells of a crash would never open again if it had to tell of that one too.
fn tries_until_now() -> u32 {
    if IS_TELLING.load(Ordering::Relaxed) {
        MOST_TRIES
    } else {
        0
    }
}

fn crash_of(told: &PanicHookInfo<'_>) -> Crash {
    let Facts { version, system } = facts();
    let opened = *OPENED.lock().unwrap_or_else(PoisonError::into_inner);
    Crash {
        at: now(),
        after: opened.map(|opened| opened.elapsed()),
        version: with_update(version, update()),
        system: system.clone(),
        place: told.location().map(ToString::to_string),
        said: text_of_the_code(told),
        calls: calls_of_now(),
    }
}

// One with values in it is a `String`.
fn text_of_the_code(told: &PanicHookInfo<'_>) -> Option<String> {
    let said = told.payload().downcast_ref::<&'static str>()?;
    Some((*said).to_owned())
}

#[cfg(any(target_vendor = "apple", target_os = "android"))]
fn calls_of_now() -> String {
    calls::calls()
}

#[cfg(not(any(target_vendor = "apple", target_os = "android")))]
fn calls_of_now() -> String {
    Backtrace::force_capture().to_string()
}

fn now() -> Moment {
    let since = UNIX_EPOCH.elapsed().unwrap_or_default();
    Moment::from_unix_millis(i64::try_from(since.as_millis()).unwrap_or(i64::MAX))
}

fn keep(file: &Path, tries: u32, crash: &str) {
    if let Err(error) = fs::write(file, format!("{tries}\n{crash}")) {
        eprintln!("aratu: what broke the app is not kept: {error}");
    }
}

fn take(file: &Path) -> Option<(String, bool)> {
    let kept = fs::read(file).ok()?;
    let kept = String::from_utf8_lossy(&kept);
    let (tries, crash) = kept.split_once('\n').unwrap_or_default();
    let tries = tries.parse().unwrap_or(MOST_TRIES);
    if tries < MOST_TRIES {
        keep(file, tries + 1, crash);
        return Some((crash.to_owned(), tries == 0));
    }
    let _ = fs::remove_file(file);
    Some((String::new(), false))
}

fn find_what_ended_it(folder: &Path) -> Option<String> {
    let crash = ended(folder)?.to_lines();
    keep(&folder.join(FILE), 1, &crash);
    Some(crash)
}

#[cfg(target_os = "android")]
fn ended(_: &Path) -> Option<Crash> {
    exits::last()
}

#[cfg(target_os = "ios")]
fn ended(folder: &Path) -> Option<Crash> {
    mark::take(folder)
}

#[cfg(not(any(target_os = "ios", target_os = "android")))]
fn ended(_: &Path) -> Option<Crash> {
    None
}

#[cfg(any(
    target_os = "ios",
    target_os = "android",
    all(test, target_vendor = "apple")
))]
fn without_a_panic(at: Moment, version: String, system: String, said: &str) -> Crash {
    Crash {
        at,
        after: None,
        version,
        system,
        place: None,
        said: Some(said.to_owned()),
        calls: String::new(),
    }
}

#[derive(Default)]
struct Left(Option<Crash>);

/// Has the phone of a headless app say at the next start that the app broke, for tests: at a place in the code such
/// as `src/boats.rs:12:5`, or by something else than a panic. `app.relaunch(run)` is that start.
pub fn leave_crash(place: Option<&str>) {
    let crash = Crash {
        at: Moment::now(),
        after: None,
        version: "1.0.0 (1)".into(),
        system: "a test".into(),
        place: place.map(ToOwned::to_owned),
        said: None,
        calls: String::new(),
    };
    on_test_phone(|Left(left)| *left = Some(crash));
}

fn tell_in_test<F: Future<Output = bool> + 'static>(tell: impl FnOnce(Crash) -> F + 'static) {
    let left = on_test_phone(|Left(left)| left.clone());
    if let Some(crash) = left.filter(|_| !is_unseen()) {
        let work = async move {
            if tell(crash).await {
                on_test_phone(|Left(left)| *left = None);
            }
        };
        unowned(|| spawn(work));
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::env;
    use std::process::Command;
    use std::rc::Rc;

    use aratu_ui::{Config, Element, Error, column, sleep, text, turn_of_unseen};

    use super::*;

    const FOLDER_OF_THE_ONE_THAT_BREAKS: &str = "ARATU_BREAKS_IN";

    type Told = Rc<RefCell<Vec<Crash>>>;

    struct Folder(PathBuf);

    impl Folder {
        fn new(name: &str) -> Self {
            let name = format!("aratu-crash-{name}-{}", std::process::id());
            let folder = env::temp_dir().join(name);
            fs::create_dir_all(&folder).expect("a folder");
            Self(folder)
        }

        fn file(&self) -> PathBuf {
            self.0.join(FILE)
        }

        fn start(&self, told: &Told, is_heard: bool) {
            let told = Rc::clone(told);
            tell_from(self.0.clone(), true, move |crash| async move {
                sleep(Duration::from_millis(5)).await;
                told.borrow_mut().push(crash);
                is_heard
            });
        }
    }

    impl Drop for Folder {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn go_on_until(is_done: impl Fn() -> bool) {
        let end = Instant::now() + Duration::from_secs(20);
        while !is_done() {
            assert!(Instant::now() < end, "it takes too long");
            turn_of_unseen();
            thread::sleep(Duration::from_millis(1));
        }
    }

    fn crash(after: Duration) -> Crash {
        Crash {
            at: "2026-12-30T22:10:05Z".parse().expect("a moment"),
            after: Some(after),
            version: "1.4.0 (37)".into(),
            system: "Android 17".into(),
            place: Some("src/harbor.rs:12:5".into()),
            said: Some("no harbor is that deep".into()),
            calls: "#00 pc 000000000020728b  libboats.so (BuildId: 5350ff)\n".into(),
        }
    }

    #[test]
    fn breaks() {
        let Some(folder) = env::var_os(FOLDER_OF_THE_ONE_THAT_BREAKS) else {
            return;
        };
        let folder = PathBuf::from(folder);
        *OPENED.lock().expect("the time") = Some(Instant::now());
        keep_panics(&folder);
        if folder.join(FILE).exists() {
            tell_from(folder, true, |crash| async move {
                crash.calls.contains("no such call") || panic!()
            });
            turn_of_unseen();
            unreachable!("it broke as it told of the first one");
        }
        let name = env::args().next().expect("the name of the test");
        let _ = panic::catch_unwind(|| panic!("a value: {name}"));
        fs::rename(folder.join(FILE), folder.join("value")).expect("a crash");
        panic!("a text of the code");
    }

    fn break_a_process_in(folder: &Folder) {
        let mut broken = Command::new(env::current_exe().expect("this test"));
        broken.args(["--exact", "crash::tests::breaks"]);
        broken.env(FOLDER_OF_THE_ONE_THAT_BREAKS, &folder.0);
        assert!(!broken.output().expect("the other process").status.success());
    }

    #[test]
    fn an_app_that_breaks_as_it_tells_of_a_crash_opens_again() {
        for after in [Duration::from_secs(1), Duration::from_mins(1)] {
            let (folder, told) = (Folder::new("handler"), Told::default());
            keep(&folder.file(), 0, &crash(after).to_lines());
            break_a_process_in(&folder);
            folder.start(&told, true);
            go_on_until(|| turn_of_unseen().is_none() && !folder.file().exists());
            assert!(told.borrow().is_empty(), "neither of the two");
        }
    }

    #[test]
    fn one_that_is_never_done_with_it_is_asked_no_more() {
        let folder = Folder::new("never");
        keep(&folder.file(), 0, &crash(Duration::from_mins(1)).to_lines());
        let asked = Rc::new(RefCell::new(0));
        for start in 1..=5 {
            let count = Rc::clone(&asked);
            tell_from(folder.0.clone(), true, move |_| async move {
                *count.borrow_mut() += 1;
                std::future::pending().await
            });
            turn_of_unseen();
            assert_eq!(*asked.borrow(), start.min(MOST_TRIES));
        }
        assert!(!folder.file().exists());
    }

    #[test]
    fn a_panic_is_kept_as_the_process_ends() {
        let folder = Folder::new("process");
        break_a_process_in(&folder);
        let with_value = fs::read_to_string(folder.0.join("value")).expect("the first");
        let (_, with_value) = with_value.split_once('\n').expect("more than a number");
        let with_value = Crash::from_lines(with_value).expect("a crash");
        assert_eq!(with_value.said, None, "a value can be of the user");
        let (crash, is_new) = take(&folder.file()).expect("the second");
        assert!(is_new);
        let crash = Crash::from_lines(&crash).expect("a crash");
        assert_eq!(crash.said.as_deref(), Some("a text of the code"));
        let place = crash.place.as_deref().expect("a place");
        assert!(place.contains("crash.rs:"), "{place}");
        assert!(crash.calls.lines().count() > 3, "{}", crash.calls);
        assert!(
            crash
                .after
                .is_some_and(|after| after < Duration::from_mins(1))
        );
        assert!(now() - crash.at < Duration::from_mins(1));
    }

    #[test]
    fn it_is_told_at_each_start_until_somebody_has_it() {
        let (folder, told) = (Folder::new("untold"), Told::default());
        keep(&folder.file(), 0, &crash(Duration::from_mins(1)).to_lines());
        for (start, is_heard) in [(1, false), (2, false), (3, true)] {
            folder.start(&told, is_heard);
            assert_eq!(told.borrow().len(), start - 1, "the app opens first");
            go_on_until(|| told.borrow().len() == start);
        }
        go_on_until(|| !folder.file().exists());
        folder.start(&told, true);
        go_on_until(|| turn_of_unseen().is_none());
        assert_eq!(
            *told.borrow(),
            [(); 3].map(|()| crash(Duration::from_mins(1)))
        );
    }

    #[test]
    fn an_app_that_broke_as_it_opened_waits_for_it_once() {
        let (folder, told) = (Folder::new("early"), Told::default());
        keep(&folder.file(), 0, &crash(Duration::from_secs(1)).to_lines());
        folder.start(&told, false);
        assert_eq!(told.borrow().len(), 1, "before the app opens");
        folder.start(&told, true);
        assert_eq!(
            told.borrow().len(),
            1,
            "a start without a network is not slow again"
        );
        go_on_until(|| told.borrow().len() == 2 && !folder.file().exists());
    }

    #[test]
    fn a_file_of_something_else_is_forgotten() {
        let (folder, told) = (Folder::new("half"), Told::default());
        for wrong in [&b""[..], b"0", b"0\n1798", b"{}\n", &[b'0', b'\n', 0xff]] {
            fs::write(folder.file(), wrong).expect("a file");
            for _ in 0..=MOST_TRIES {
                folder.start(&told, true);
                turn_of_unseen();
            }
            assert!(told.borrow().is_empty() && !folder.file().exists());
        }
    }

    #[test]
    fn it_is_read_back_as_it_was() {
        let whole = crash(Duration::from_millis(2_140));
        assert_eq!(Crash::from_lines(&whole.to_lines()), Some(whole.clone()));
        let little = Crash {
            after: None,
            place: None,
            said: None,
            calls: String::new(),
            ..whole.clone()
        };
        assert_eq!(Crash::from_lines(&little.to_lines()), Some(little));
        let of_two_lines = Crash {
            said: Some("no harbor\nis that deep".into()),
            ..whole.clone()
        };
        assert_eq!(Crash::from_lines(&of_two_lines.to_lines()), Some(whole));
        for half in ["", "1798", "1798\n12\n1.4.0"] {
            assert_eq!(Crash::from_lines(half), None, "{half}");
        }
    }

    #[test]
    fn its_text_is_for_a_server_and_for_the_tool() {
        let mut crash = crash(Duration::from_millis(2_140));
        assert_eq!(
            crash.to_string(),
            "1.4.0 (37) on Android 17, 2026-12-30T22:10:05.000Z, 2.1 s after it opened\n\
             panicked at src/harbor.rs:12:5: no harbor is that deep\n\
             #00 pc 000000000020728b  libboats.so (BuildId: 5350ff)\n"
        );
        (crash.after, crash.place) = (None, None);
        (crash.said, crash.calls) = (Some("signal 11 in native code".into()), String::new());
        assert_eq!(
            crash.to_string(),
            "1.4.0 (37) on Android 17, 2026-12-30T22:10:05.000Z\n\
             ended without a panic: signal 11 in native code\n"
        );
    }

    #[test]
    fn a_test_says_that_the_app_broke() {
        thread_local! {
            static HEARD: RefCell<Vec<Option<String>>> = const { RefCell::new(Vec::new()) };
        }
        fn run() -> Result<(), Error> {
            on_crash(|crash| async move {
                HEARD.with_borrow_mut(|heard| heard.push(crash.place));
                HEARD.with_borrow(Vec::len) > 1
            });
            aratu_ui::run(Config::default(), app)
        }
        fn app() -> Element {
            column().child(text("Boats"))
        }
        let mut app = Headless::launch(run);
        app.settle();
        assert!(HEARD.with_borrow(Vec::is_empty));
        leave_crash(Some("src/boats.rs:12:5"));
        for heard in [1, 2, 2] {
            app.relaunch(run);
            app.settle();
            assert_eq!(HEARD.with_borrow(Vec::len), heard);
        }
        let place = Some("src/boats.rs:12:5".to_owned());
        assert_eq!(HEARD.take(), [place.clone(), place]);
    }
}
