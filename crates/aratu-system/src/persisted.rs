//! Signals whose values are kept in a file.

#[cfg(debug_assertions)]
mod form;
#[cfg(debug_assertions)]
mod told;

use std::any::Any;
use std::cell::RefCell;
use std::collections::{BTreeMap, BTreeSet, HashMap};
use std::fs::{self, File};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError, Weak};
use std::time::Duration;

use aratu_ui::{
    AppState, Signal, after, app_state, background, code_version, effect, launch_number, signal,
    spawn, unowned, untrack, works_unseen,
};
use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::Value;

use crate::StorageErrorKind::{ValueNotKept, ValueNotRead};
use crate::storage_error::{note, tell};
use crate::{data_directory, test_phone};

const WRITE_DELAY: Duration = Duration::from_millis(200);

struct Entry {
    signal: Box<dyn Any>,
    to_json: Box<dyn Fn() -> serde_json::Result<Value>>,
    is_changed: bool,
    #[cfg(debug_assertions)]
    read: told::Read,
}

type Key = (String, u32);

struct Store {
    entries: HashMap<Key, Entry>,
    has_unwritten: bool,
    file: Arc<StoreFile>,
}

struct StoreFile {
    path: PathBuf,
    launch: u32,
    values: Mutex<Values>,
    why_unread: Option<String>,
    can_be_written: bool,
    writing: Mutex<()>,
}

#[derive(Default)]
struct Values {
    all: BTreeMap<String, Value>,
    not_on_disk: BTreeSet<String>,
}

struct Written {
    changed: BTreeSet<String>,
    kept: Result<(), String>,
}

// An app that opens while it works unseen does so on another thread. Both have the values of one file then, or the
// one that writes last would take back what the other changed.
static OPEN_FILES: Mutex<Vec<Weak<StoreFile>>> = Mutex::new(Vec::new());

thread_local! {
    static STORE: RefCell<Option<Store>> = const { RefCell::new(None) };
}

/// A signal kept on the disk, 0.2 s after a change and as the app is left. One key is one signal. If
/// what is there is no `T`, it is `initial`: a field that is new in `T` needs `#[serde(default)]`.
pub fn persisted<T>(key: &str, initial: T) -> Signal<T>
where
    T: Serialize + DeserializeOwned + 'static,
{
    if let Some(signal) = with_store(|store| store.signal(key)) {
        return signal;
    }
    let value = find(key).and_then(|json| read(key, json));
    let value = value.unwrap_or(initial);
    #[cfg(debug_assertions)]
    if told::is_asked()
        && let Ok(json) = serde_json::to_value(&value)
    {
        told::note(key, &json, read_again::<T>);
    }
    unowned(|| {
        let signal = signal(value);
        let is_first = with_store(|store| store.add(key, signal));
        if is_first {
            write_when_hidden();
            #[cfg(feature = "hosted")]
            aratu_ui::when_an_app_hides(write_now);
        }
        watch((key.to_owned(), code_version()), signal);
        signal
    })
}

fn find(key: &str) -> Option<Value> {
    let (value, why) = with_store(|store| (store.value(key), store.file.why_unread.clone()));
    if let Some(why) = why.filter(|_| value.is_none()) {
        tell(ValueNotRead, key, &why);
    }
    value
}

// The error of `serde` may have a part of the value, so it is only for the console.
fn read<T: DeserializeOwned>(key: &str, json: Value) -> Option<T> {
    let error = match T::deserialize(&json) {
        Ok(value) => return Some(value),
        Err(error) => error,
    };
    eprintln!(
        "what is kept for {key:?} cannot be read, and starts again: {error}. A field that is new \
         needs `#[serde(default)]`. The old value is kept for \"{key}.unread\"."
    );
    tell(
        ValueNotRead,
        key,
        "it is not of the type that the app has now",
    );
    let set_aside = |store: &mut Store| {
        store
            .file
            .values()
            .all
            .insert(format!("{key}.unread"), json)
    };
    with_store(set_aside);
    None
}

#[cfg(debug_assertions)]
fn read_again<T: DeserializeOwned>(json: &Value) -> Result<(), String> {
    let read = T::deserialize(json).map(drop);
    read.map_err(|error| error.to_string())
}

fn with_store<R>(f: impl FnOnce(&mut Store) -> R) -> R {
    let open = || Store::open(data_directory().join("persisted.json"));
    STORE.with_borrow_mut(|store| {
        store.take_if(|store| store.file.launch != launch_number());
        f(store.get_or_insert_with(open))
    })
}

fn watch<T: 'static>(key: Key, signal: Signal<T>) {
    let mut is_mounting = true;
    effect(move || {
        signal.with(|_| ());
        let is_change = !std::mem::take(&mut is_mounting);
        if is_change && with_store(|store| store.mark_changed(&key)) {
            write_soon();
        }
    });
}

// An app that nobody sees can end before the delay has passed.
fn write_soon() {
    if untrack(app_state) == AppState::Hidden || works_unseen() {
        write_now();
    } else {
        unowned(|| after(WRITE_DELAY, write_in_background));
    }
}

fn write_in_background() {
    if let Some(file) = with_store(Store::prepare_file) {
        let answer = test_phone::storage_answers();
        let write = async move {
            if let Some(written) = background(move || file.write_pending(answer)).await {
                note_written(written);
            }
        };
        unowned(|| spawn(write));
    }
}

fn write_when_hidden() {
    effect(|| {
        if app_state() == AppState::Hidden {
            write_now();
        }
    });
}

// Also what is already waiting for a thread, because the system can end a hidden app.
fn write_now() {
    let file = with_store(Store::prepare_file);
    let answer = test_phone::storage_answers();
    if let Some(written) = file.and_then(|file| file.write_pending(answer)) {
        note_written(written);
    }
}

fn note_written(Written { changed, kept }: Written) {
    for key in changed {
        note(ValueNotKept, &key, kept.clone());
    }
}

impl Store {
    fn open(path: PathBuf) -> Self {
        Self {
            entries: HashMap::new(),
            has_unwritten: false,
            file: StoreFile::open(path),
        }
    }

    fn signal<T: 'static>(&self, key: &str) -> Option<Signal<T>> {
        let entry = self.entries.get(&(key.to_owned(), code_version()))?;
        let Some(signal) = entry.signal.downcast_ref() else {
            panic!("`persisted` has two types for the key {key:?}");
        };
        Some(*signal)
    }

    fn value(&mut self, key: &str) -> Option<Value> {
        self.update_values();
        self.file.values().all.get(key).cloned()
    }

    fn add<T>(&mut self, key: &str, signal: Signal<T>) -> bool
    where
        T: Serialize + DeserializeOwned + 'static,
    {
        let is_first = self.entries.is_empty();
        let to_json = |value: &T| serde_json::to_value(value);
        let entry = Entry {
            signal: Box::new(signal),
            to_json: Box::new(move || signal.with_untracked(to_json)),
            is_changed: false,
            #[cfg(debug_assertions)]
            read: read_again::<T>,
        };
        self.entries.insert((key.to_owned(), code_version()), entry);
        is_first
    }

    fn mark_changed(&mut self, key: &Key) -> bool {
        if let Some(entry) = self.entries.get_mut(key) {
            entry.is_changed = true;
        }
        !std::mem::replace(&mut self.has_unwritten, true)
    }

    fn update_values(&mut self) {
        for ((key, _), entry) in &mut self.entries {
            if std::mem::take(&mut entry.is_changed) {
                match (entry.to_json)() {
                    Ok(value) => {
                        #[cfg(debug_assertions)]
                        told::note(key, &value, entry.read);
                        let mut values = self.file.values();
                        values.all.insert(key.clone(), value);
                        values.not_on_disk.insert(key.clone());
                    }
                    Err(error) => {
                        eprintln!("cannot keep the value of {key:?}: {error}");
                        tell(ValueNotKept, key, "it cannot be written as JSON");
                    }
                }
            }
        }
    }

    fn prepare_file(&mut self) -> Option<Arc<StoreFile>> {
        if std::mem::take(&mut self.has_unwritten) {
            self.update_values();
        }
        let file = &self.file;
        if !file.can_be_written {
            let why = file.why_unread.as_deref().unwrap_or_default();
            let changed = std::mem::take(&mut file.values().not_on_disk);
            for key in changed {
                tell(ValueNotKept, &key, why);
            }
        }
        let has_more = !file.values().not_on_disk.is_empty();
        has_more.then(|| Arc::clone(file))
    }
}

impl StoreFile {
    fn open(path: PathBuf) -> Arc<Self> {
        let mut open = lock(&OPEN_FILES);
        open.retain(|file| file.strong_count() > 0);
        let is_the_same = |file: &Arc<Self>| {
            file.can_be_written && file.launch == launch_number() && file.path == path
        };
        let known = open.iter().filter_map(Weak::upgrade).find(is_the_same);
        known.unwrap_or_else(|| {
            let file = Arc::new(Self::read(path));
            open.push(Arc::downgrade(&file));
            file
        })
    }

    fn read(path: PathBuf) -> Self {
        let answer = test_phone::storage_answers().map_err(io::Error::other);
        let found = answer.and_then(|()| read_values(&path));
        let can_be_written = found.is_ok();
        let (all, why_unread) = found.unwrap_or_else(|error| {
            let name = path.display();
            eprintln!("cannot read {name}, so nothing is written over it: {error}");
            let why = format!("the file of all the values cannot be read: {error}");
            (BTreeMap::new(), Some(why))
        });
        let values = Values {
            all,
            ..Values::default()
        };
        Self {
            path,
            launch: launch_number(),
            values: Mutex::new(values),
            why_unread,
            can_be_written,
            writing: Mutex::default(),
        }
    }

    fn values(&self) -> MutexGuard<'_, Values> {
        lock(&self.values)
    }

    fn write_pending(&self, answer: Result<(), String>) -> Option<Written> {
        let _writing = lock(&self.writing);
        let mut values = self.values();
        let changed = std::mem::take(&mut values.not_on_disk);
        if changed.is_empty() {
            return None;
        }
        let json = serde_json::to_vec(&values.all);
        drop(values);
        let write = || -> io::Result<()> { replace_file(&self.path, &json?) };
        let kept = answer.and_then(|()| write().map_err(|error| error.to_string()));
        if kept.is_err() {
            self.values().not_on_disk.extend(changed.iter().cloned());
        }
        Some(Written { changed, kept })
    }
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

fn read_values(path: &Path) -> io::Result<(BTreeMap<String, Value>, Option<String>)> {
    let content = match fs::read(path) {
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Ok(Default::default()),
        content => content?,
    };
    let error = match serde_json::from_slice(&content) {
        Ok(values) => return Ok((values, None)),
        Err(error) => error,
    };
    let aside = path.with_extension("unread.json");
    fs::rename(path, &aside)?;
    let (path, aside) = (path.display(), aside.display());
    eprintln!("{path} is damaged, and all starts again: {error}. It is in {aside} now.");
    let why = "the file of all the values is damaged";
    Ok((BTreeMap::new(), Some(why.into())))
}

fn replace_file(path: &Path, content: &[u8]) -> io::Result<()> {
    let new = path.with_extension("new");
    let mut file = File::create(&new)?;
    file.write_all(content)?;
    file.sync_all()?;
    fs::rename(new, path)
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::channel;
    use std::thread;

    use aratu_ui::{Config, Headless, column, run_unseen, text, turn_of_unseen, wake_unseen_by};
    use serde::Deserialize;

    use super::*;

    fn app_with_file(path: &Path) -> Headless {
        let app = Headless::new(100.0, 100.0, 1.0, || column().child(text("App")));
        STORE.set(Some(Store::open(path.to_owned())));
        app
    }

    #[test]
    fn each_app_begins_with_nothing_and_finds_its_own_again() {
        let run = || {
            aratu_ui::run(Config::default(), || {
                let books = persisted("books", Vec::<String>::new());
                let add = move || books.update(|books| books.push("Dune".into()));
                text(move || format!("{} books", books.with(Vec::len))).on_tap(add)
            })
        };
        let mut app = Headless::launch(run);
        app.tap("0 books");
        app.relaunch(run);
        app.tap("1 books");
        app.relaunch(run);
        assert!(app.find("2 books").is_some());
        drop(app);
        assert!(Headless::launch(run).find("0 books").is_some());
    }

    #[test]
    fn what_an_app_changes_as_it_is_hidden_is_kept() {
        let run = || {
            aratu_ui::run(Config::default(), || {
                let visits = persisted("visits", 0);
                effect(move || {
                    if app_state() == AppState::Hidden {
                        visits.update(|visits| *visits += 1);
                    }
                });
                text(move || format!("Left {} times", visits.get()))
            })
        };
        let mut app = Headless::launch(run);
        app.relaunch(run);
        assert!(app.find("Left 1 times").is_some());
    }

    #[test]
    fn values_are_there_when_the_app_starts_again() {
        let path = std::env::temp_dir().join(format!("persisted-{}.json", std::process::id()));
        let mut app = app_with_file(&path);
        let volume = persisted("volume", 3);
        let names = persisted("names", Vec::<String>::new());
        volume.set(7);
        volume.set(8);
        names.update(|names| names.push("Ana".into()));
        persisted("read before they are written", 0);
        assert!(!path.exists());
        app.advance(0.3);
        app.settle();

        drop(app);
        let _app = app_with_file(&path);
        assert_eq!(persisted("volume", 3).get(), 8);
        assert_eq!(persisted("names", Vec::<String>::new()).get(), ["Ana"]);
        assert_eq!(persisted("other", 1).get(), 1);
        fs::remove_file(path).expect("the file of this test");
    }

    #[test]
    fn a_damaged_file_is_set_aside() {
        let path = std::env::temp_dir().join(format!("damaged-{}.json", std::process::id()));
        let damaged = br#"{"volume":8"#;
        fs::write(&path, damaged).expect("a file");
        let mut app = app_with_file(&path);
        let volume = persisted("volume", 3);
        assert_eq!(volume.get(), 3);
        volume.set(5);
        app.advance(0.3);
        app.settle();
        assert_eq!(fs::read(&path).expect("the new one"), br#"{"volume":5}"#);
        let aside = path.with_extension("unread.json");
        assert_eq!(fs::read(&aside).expect("the old one"), damaged);
        for file in [path, aside] {
            fs::remove_file(file).expect("the files of this test");
        }
    }

    #[test]
    fn what_cannot_be_read_now_is_not_written_over() {
        let path = std::env::temp_dir().join(format!("folder-{}", std::process::id()));
        fs::create_dir(&path).expect("a folder, which is no file to read");
        let mut app = app_with_file(&path);
        let volume = persisted("volume", 3);
        volume.set(5);
        app.advance(0.3);
        app.settle();
        assert_eq!(volume.get(), 5, "the app goes on");
        fs::remove_dir(path).expect("as it was");
    }

    #[test]
    fn a_value_is_written_though_another_is_read_before() {
        let _app = app_with_file(Path::new(""));
        persisted("volume", 3).set(8);
        persisted("brightness", 5);
        assert!(with_store(Store::prepare_file).is_some());
    }

    #[test]
    fn a_value_that_json_cannot_hold_leaves_the_last_one() {
        let mut app = app_with_file(Path::new(""));
        let empty = HashMap::<(u8, u8), u8>::new();
        let board = persisted("board", empty.clone());
        board.update(|board| *board = empty.clone());
        assert!(with_store(Store::prepare_file).is_some());
        board.update(|board| {
            board.insert((1, 2), 3);
        });
        assert!(with_store(Store::prepare_file).is_some());
        let stored = with_store(|store| store.value("board"));
        assert_eq!(stored, Some(Value::Object(serde_json::Map::new())));
        app.settle();
    }

    #[test]
    fn random_changes_are_all_there_after_a_restart() {
        const KEYS: [&str; 5] = ["a", "b", "c", "d", "e"];
        let path = std::env::temp_dir().join(format!("random-{}.json", std::process::id()));
        for seed in 1..=24_u64 {
            let mut state = seed;
            let mut random = move |below: u64| {
                state ^= state << 13;
                state ^= state >> 7;
                state ^= state << 17;
                state % below
            };
            let _ = fs::remove_file(&path);
            let mut app = app_with_file(&path);
            let mut expected = HashMap::new();
            for step in 0..40 {
                let key = KEYS[random(5) as usize];
                match random(8) {
                    0..4 => {
                        let value = random(4);
                        persisted(key, 0).set(value);
                        expected.insert(key, value);
                    }
                    4 | 5 => {
                        let value = expected.get(key).copied().unwrap_or(0);
                        assert_eq!(persisted(key, 0).get(), value, "seed {seed}, step {step}");
                    }
                    6 => app.advance(0.15),
                    _ => {
                        app.advance(0.3);
                        app.settle();
                        drop(app);
                        app = app_with_file(&path);
                    }
                }
            }
            app.advance(0.3);
            app.settle();
        }
        fs::remove_file(path).expect("the file of this test");
    }

    #[test]
    fn hiding_the_app_writes_what_waits_for_a_thread() {
        let path = std::env::temp_dir().join(format!("hidden-{}.json", std::process::id()));
        let mut app = app_with_file(&path);
        persisted("volume", 3).set(8);
        with_store(Store::prepare_file).expect("something to write");
        assert!(!path.exists());
        write_now();
        assert_eq!(fs::read(&path).expect("the file"), br#"{"volume":8}"#);
        app.settle();
        fs::remove_file(path).expect("the file of this test");
    }

    #[test]
    fn what_is_changed_while_nobody_sees_the_app_is_written_before_it_ends() {
        let on_android = || {
            let work = || Some(async { persisted("news", 0).set(3) });
            assert!(run_unseen(|| (), work, Duration::from_secs(20)));
        };
        let on_an_iphone = || {
            wake_unseen_by(|| ());
            spawn(async { persisted("news", 0).set(3) });
            turn_of_unseen();
        };
        for (at, do_work) in [on_android, on_an_iphone].into_iter().enumerate() {
            let name = format!("unseen-{at}-{}.json", std::process::id());
            let path = std::env::temp_dir().join(name);
            STORE.set(Some(Store::open(path.clone())));
            do_work();
            assert_eq!(fs::read(&path).expect("the file"), br#"{"news":3}"#);
            fs::remove_file(path).expect("the file of this test");
        }
    }

    #[test]
    fn an_app_that_opens_while_it_works_unseen_loses_nothing_of_either() {
        let path = std::env::temp_dir().join(format!("both-{}.json", std::process::id()));
        fs::write(&path, br#"{"draft":"","news":0}"#).expect("what was kept before");
        let (began, has_begun) = channel();
        let (opened, is_open) = channel::<()>();
        let of_unseen = path.clone();
        let unseen = thread::spawn(move || {
            STORE.set(Some(Store::open(of_unseen)));
            let work = async move {
                let news = persisted("news", 0);
                began.send(()).expect("an app that opens");
                is_open.recv().expect("an app that has opened");
                news.set(3);
            };
            assert!(run_unseen(|| (), || Some(work), Duration::from_secs(20)));
        });
        has_begun.recv().expect("work");
        STORE.set(Some(Store::open(path.clone())));
        persisted("draft", String::new()).set("Hi".into());
        write_now();
        opened.send(()).expect("work that goes on");
        unseen.join().expect("work without a panic");
        let kept = fs::read(&path).expect("the file");
        assert_eq!(kept, br#"{"draft":"Hi","news":3}"#);
        persisted("draft", String::new()).set("Hi there".into());
        write_now();
        let kept = fs::read(&path).expect("the file");
        assert_eq!(kept, br#"{"draft":"Hi there","news":3}"#);
        fs::remove_file(path).expect("the file of this test");
    }

    #[test]
    fn a_key_has_one_signal() {
        let _app = app_with_file(Path::new(""));
        let (first, second) = (persisted("sound", true), persisted("sound", true));
        first.set(false);
        assert!(!second.get());
    }

    #[test]
    fn a_new_version_of_the_code_gets_new_signals_with_the_same_values() {
        let mut app = app_with_file(Path::new(""));
        let volume = persisted("volume", 3);
        volume.set(8);
        app.reload(|| {
            assert_eq!(persisted("volume", 3).get(), 8);
            persisted("volume", 3).set(9);
            text("App")
        });
        assert_eq!(volume.get(), 8);
        assert_eq!(persisted("volume", 3).get(), 9);
    }

    #[test]
    fn values_change_together_and_are_written_once() {
        let path = std::env::temp_dir().join(format!("together-{}.json", std::process::id()));
        let _app = app_with_file(&path);
        let signals = ["a", "b", "c"].map(|key| persisted(key, 0));
        for signal in signals {
            signal.set(1);
        }
        let file = with_store(Store::prepare_file).expect("something to write");
        let written = file.write_pending(Ok(())).expect("it was not there");
        assert_eq!(written.changed.len(), 3);
        assert!(with_store(Store::prepare_file).is_none());
        fs::remove_file(path).expect("the file of this test");
    }

    #[test]
    fn a_value_that_cannot_be_read_starts_again() {
        #[derive(Debug, PartialEq, Serialize, Deserialize)]
        enum Size {
            Small,
            Large,
        }
        let _app = app_with_file(Path::new(""));
        with_store(|store| store.file.values().all.insert("size".into(), "Huge".into()));
        persisted("size", Size::Small).with(|size| assert_eq!(*size, Size::Small));
        assert_eq!(persisted("size.unread", String::new()).get(), "Huge");
        with_store(|store| {
            store
                .file
                .values()
                .all
                .insert("other".into(), "Large".into())
        });
        persisted("other", Size::Small).with(|size| assert_eq!(*size, Size::Large));
    }
}
