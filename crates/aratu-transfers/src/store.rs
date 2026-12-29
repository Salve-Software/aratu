//! What is kept of the transfers on the disk: a log with a line for each change, where the last one of a transfer
//! counts. The app, the network and the system change it, each on a thread of its own.

use std::collections::HashMap;
use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use aratu_system::local_directory;
use aratu_ui::net::Error;
use aratu_ui::{Headless, background};
use serde::{Deserialize, Serialize};

use crate::record::{End, Id, Kind, Record, Start};

const FOLDER: &str = "transfers";
const LOG: &str = "log.json";
const NEW_LOG: &str = "new.json";
const LINES_THAT_MAY_BE_OLD: usize = 64;

static KEPT: Mutex<Option<Kept>> = Mutex::new(None);

struct Kept {
    folder: PathBuf,
    records: HashMap<Id, Record>,
    lines: usize,
}

#[derive(Serialize, Deserialize)]
enum Line {
    Is(Box<Record>),
    Forgotten(Id),
}

#[derive(Clone, Debug)]
pub(crate) struct Store(PathBuf);

// In a test the disk is read and written at once, so that only the time of the app passes.
pub(crate) async fn on_the_disk<T: Send + 'static>(work: impl FnOnce() -> T + Send + 'static) -> T {
    if Headless::is_asked() {
        work()
    } else {
        background(work).await
    }
}

fn remove_file(path: &Path) {
    let _it_may_not_be_there = fs::remove_file(path);
}

// It begins with the end of the one before, which may be only half there after a crash.
fn add_line(log: &mut impl Write, line: &Line) -> io::Result<()> {
    let mut json = vec![b'\n'];
    serde_json::to_writer(&mut json, line)?;
    log.write_all(&json)
}

impl Kept {
    fn read(folder: PathBuf) -> Self {
        let log = fs::read(folder.join(LOG)).unwrap_or_default();
        let (mut records, mut lines) = (HashMap::new(), 0);
        for line in log.split(|byte| *byte == b'\n') {
            match serde_json::from_slice(line) {
                Ok(Line::Is(record)) => drop(records.insert(record.id(), *record)),
                Ok(Line::Forgotten(id)) => drop(records.remove(&id)),
                Err(_) => continue,
            }
            lines += 1;
        }
        Self {
            folder,
            records,
            lines,
        }
    }

    fn add(&mut self, line: &Line) -> io::Result<()> {
        if self.lines > self.records.len() * 2 + LINES_THAT_MAY_BE_OLD {
            return self.write_anew();
        }
        fs::create_dir_all(&self.folder)?;
        let mut log = OpenOptions::new();
        let mut log = log.create(true).append(true).open(self.folder.join(LOG))?;
        self.lines += 1;
        add_line(&mut log, line)
    }

    fn write_anew(&mut self) -> io::Result<()> {
        let new = self.folder.join(NEW_LOG);
        let mut log = Vec::new();
        for record in self.records.values() {
            add_line(&mut log, &Line::Is(Box::new(record.clone())))?;
        }
        let mut file = File::create(&new)?;
        file.write_all(&log)?;
        file.sync_all()?;
        self.lines = self.records.len();
        fs::rename(new, self.folder.join(LOG))
    }
}

impl Kept {
    fn in_their_order(&self) -> Vec<Record> {
        let mut records: Vec<_> = self.records.values().cloned().collect();
        records.sort_by_key(|record| record.number);
        records
    }
}

impl Store {
    pub(crate) fn of_this_app() -> Self {
        Self::in_folder(&local_directory())
    }

    pub(crate) fn in_folder(folder: &Path) -> Self {
        Self(folder.join(FOLDER))
    }

    fn file(&self, id: Id, kind: &str) -> PathBuf {
        self.0.join(format!("{:016x}.{kind}", id.0))
    }

    pub(crate) fn part(&self, id: Id) -> PathBuf {
        self.file(id, "part")
    }

    pub(crate) fn body(&self, id: Id) -> PathBuf {
        self.file(id, "body")
    }

    fn answer(&self, id: Id) -> PathBuf {
        self.file(id, "answer")
    }

    pub(crate) fn length_of_part(&self, id: Id) -> u64 {
        fs::metadata(self.part(id)).map_or(0, |about| about.len())
    }

    fn with<R>(&self, f: impl FnOnce(&mut Kept) -> R) -> R {
        let mut kept = KEPT.lock().unwrap_or_else(PoisonError::into_inner);
        let kept = match &mut *kept {
            Some(kept) if kept.folder == self.0 => kept,
            other => other.insert(Kept::read(self.0.clone())),
        };
        f(kept)
    }

    // As an app begins, what is on the disk counts. It may have ended while it deleted some of it, and returns
    // these as the second ones.
    pub(crate) fn read_all(&self) -> (Vec<Record>, Vec<Id>) {
        let mut records = self.with(|kept| {
            *kept = Kept::read(self.0.clone());
            kept.in_their_order()
        });
        let leaving: Vec<_> = records.extract_if(.., |it| it.is_leaving).collect();
        for record in &leaving {
            self.forget(record);
        }
        (records, leaving.iter().map(Record::id).collect())
    }

    pub(crate) fn read(&self, id: Id) -> Option<Record> {
        self.with(|kept| kept.records.get(&id).cloned())
    }

    pub(crate) fn under_way(&self, start: Start) -> Option<Record> {
        let record = self.read(start.id)?;
        (record.start() == start && record.is_under_way()).then_some(record)
    }

    #[cfg(any(target_os = "android", test))]
    pub(crate) fn all_under_way(&self) -> Vec<Record> {
        let mut records = self.with(|kept| kept.in_their_order());
        records.retain(Record::is_under_way);
        records
    }

    pub(crate) fn put(&self, record: Record) -> io::Result<()> {
        self.with(|kept| {
            kept.records.insert(record.id(), record.clone());
            kept.add(&Line::Is(Box::new(record)))
        })
    }

    pub(crate) fn change(&self, start: Start, change: impl FnOnce(&mut Record)) -> bool {
        self.with(|kept| {
            let own = kept.records.get_mut(&start.id);
            let Some(record) = own.filter(|record| record.start() == start) else {
                return false;
            };
            change(record);
            let line = Line::Is(Box::new(record.clone()));
            if let Err(error) = kept.add(&line) {
                eprintln!("cannot keep how far the transfers are: {error}");
            }
            true
        })
    }

    pub(crate) fn end(&self, start: Start, end: &End) -> bool {
        let mut end = end.clone();
        if let End::Answered(answer) = &mut end {
            let body = std::mem::take(&mut answer.body);
            remove_file(&self.answer(start.id));
            if !body.is_empty()
                && let Err(error) = fs::write(self.answer(start.id), body)
            {
                eprintln!("cannot keep the answer of a server: {error}");
            }
        }
        let is_of_now = self.change(start, |record| record.end = Some(end));
        if self.read(start.id).is_some_and(|record| record.is_done()) {
            remove_file(&self.part(start.id));
            remove_file(&self.body(start.id));
        }
        is_of_now
    }

    pub(crate) fn body_of_answer(&self, id: Id) -> Vec<u8> {
        fs::read(self.answer(id)).unwrap_or_default()
    }

    pub(crate) fn begin_to_forget(&self, id: Id) {
        let start = self.read(id).map(|record| record.start());
        let leave = |record: &mut Record| (record.is_wanted, record.is_leaving) = (false, true);
        if let Some(start) = start {
            self.change(start, leave);
        }
    }

    pub(crate) fn forget(&self, record: &Record) {
        let id = record.id();
        self.remove_files(id);
        remove_target(&record.kind);
        self.with(|kept| {
            if kept.records.remove(&id).is_some()
                && let Err(error) = kept.add(&Line::Forgotten(id))
            {
                eprintln!("cannot forget a transfer: {error}");
            }
        });
    }

    pub(crate) fn remove_files(&self, id: Id) {
        for file in [self.part(id), self.body(id), self.answer(id)] {
            remove_file(&file);
        }
    }
}

pub(crate) fn failed(why: &str, error: &io::Error) -> End {
    End::Failed(Error::Other(format!("{why}: {error}")))
}

pub(crate) fn remove_target(kind: &Kind) {
    if let Kind::Download(place) = kind {
        remove_file(&place.path());
    }
}

pub(crate) fn move_file(from: &Path, to: &Path) -> io::Result<()> {
    if let Some(folder) = to.parent() {
        fs::create_dir_all(folder)?;
    }
    fs::rename(from, to).or_else(|_| {
        fs::copy(from, to)?;
        fs::remove_file(from)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::place::Place;
    use crate::record::Asked;
    use crate::test_server::folder;

    fn record(number: u32) -> Record {
        let name = format!("photo {number}");
        Record {
            number,
            ..Record::new(name, Kind::Upload, Asked::default())
        }
    }

    fn numbers(store: &Store) -> Vec<u32> {
        let (records, _) = store.read_all();
        records.iter().map(|record| record.number).collect()
    }

    #[test]
    fn what_a_crash_left_half_written_is_left_out() {
        let folder = folder("half");
        let store = Store::in_folder(&folder);
        store.put(record(1)).expect("room on the disk");
        store.put(record(2)).expect("room on the disk");
        let log = store.0.join(LOG);
        let written = fs::read(&log).expect("a log");
        fs::write(&log, &written[..written.len() - 9]).expect("room on the disk");
        assert_eq!(numbers(&store), [1]);
        store.put(record(3)).expect("room on the disk");
        store.forget(&record(1));
        assert_eq!(numbers(&store), [3]);
        fs::remove_dir_all(folder).expect("the folder of this test");
    }

    #[test]
    fn what_was_on_its_way_out_as_the_app_ended_goes_as_it_opens() {
        let folder = folder("leaving");
        let store = Store::in_folder(&folder);
        let film = folder.join("film");
        let leaving = Record {
            kind: Kind::Download(Place::Elsewhere(film.clone())),
            ..record(1)
        };
        let part = store.part(leaving.id());
        store.put(leaving.clone()).expect("room on the disk");
        store.put(record(2)).expect("room on the disk");
        for file in [&film, &part] {
            fs::write(file, "7").expect("room on the disk");
        }
        store.begin_to_forget(leaving.id());
        assert!(film.exists(), "somebody may still write to it");
        let (records, left) = store.read_all();
        assert_eq!((records, left), (vec![record(2)], vec![leaving.id()]));
        assert!(!film.exists() && !part.exists());
        assert_eq!(store.read_all().1, []);
        fs::remove_dir_all(folder).expect("the folder of this test");
    }

    #[test]
    fn the_log_stays_as_short_as_what_it_has() {
        let folder = folder("log");
        let store = Store::in_folder(&folder);
        for number in 1..=3 {
            store.put(record(number)).expect("room on the disk");
        }
        let length = || fs::metadata(store.0.join(LOG)).expect("a log").len();
        let (short, start) = (length(), record(2).start());
        for time in 0..1_000 {
            assert!(store.change(start, |record| record.bytes.done = time));
        }
        assert!(length() < short * 30, "{} bytes", length());
        assert_eq!(numbers(&store), [1, 2, 3]);
        assert_eq!(store.read(start.id).expect("a record").bytes.done, 999);
        fs::remove_dir_all(folder).expect("the folder of this test");
    }
}
