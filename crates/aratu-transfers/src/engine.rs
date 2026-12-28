//! One try of a transfer, from where its file is to the end, on whatever thread the network tells of it.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Write};
use std::path::PathBuf;
use std::time::{Duration, Instant};

use aratu_ui::net::{Error, Receive, Request, Response, Result};
use aratu_ui::now;

use crate::Bytes;
use crate::record::{End, Id, Kind, Record, Start};
use crate::store::{Store, failed, move_file};

const BETWEEN_NEWS: Duration = Duration::from_millis(50);
const LONGEST_ANSWER: usize = 1 << 20;
const LONGEST_WAIT: Duration = Duration::from_hours(1);
const PART: u16 = 206;
const NO_SUCH_PART: u16 = 416;

pub(crate) enum Told {
    Moved(Bytes),
    Over(Outcome),
}

pub(crate) enum Outcome {
    Ended(End),
    Broke(Break),
}

pub(crate) struct Break {
    pub(crate) why: End,
    pub(crate) wait: Option<Duration>,
}

pub(crate) type Tell = Box<dyn FnMut(Told) + Send>;

#[derive(Default)]
pub(crate) struct Pace(Option<Instant>);

impl Pace {
    pub(crate) fn is_time_to_tell(&mut self, bytes: Bytes) -> bool {
        let now = now();
        let is_soon = |last| now.saturating_duration_since(last) < BETWEEN_NEWS;
        let is_told = bytes.whole == Some(bytes.done) || !self.0.is_some_and(is_soon);
        if is_told {
            self.0 = Some(now);
        }
        is_told
    }
}

// Others of the same request may well be answered, and for these it has no sense to try.
fn is_for_good(error: &Error) -> bool {
    matches!(
        error,
        Error::InvalidUrl(_) | Error::Untrusted | Error::Unsupported
    )
}

fn is_soon_over(status: u16) -> bool {
    matches!(status, 408 | 429 | 500 | 502 | 503 | 504)
}

pub(crate) fn outcome_of(answer: Response) -> Outcome {
    if !is_soon_over(answer.status) {
        return Outcome::Ended(End::Answered(answer));
    }
    let seconds = answer.header("Retry-After");
    let seconds = seconds.and_then(|seconds| seconds.trim().parse().ok());
    Outcome::Broke(Break {
        wait: seconds.map(|seconds| Duration::from_secs(seconds).min(LONGEST_WAIT)),
        why: End::Answered(answer),
    })
}

pub(crate) fn outcome_of_error(error: Error) -> Outcome {
    if is_for_good(&error) {
        return Outcome::Ended(End::Failed(error));
    }
    let why = End::Failed(error);
    Outcome::Broke(Break { why, wait: None })
}

pub(crate) fn request_for(store: &Store, record: &Record) -> Request {
    let request = record.asked.request();
    if record.kind == Kind::Upload {
        return request;
    }
    let request = request.header("Accept-Encoding", "identity");
    match (store.length_of_part(record.id()), &record.version) {
        (there, Some(version)) if there > 0 => request
            .header("Range", format!("bytes={there}-"))
            .header("If-Range", version),
        _ => request,
    }
}

pub(crate) fn receiver(store: Store, record: &Record, tell: Tell) -> Box<dyn Receive> {
    let (answer, pace) = (Collected::default(), Pace::default());
    match &record.kind {
        Kind::Download(place) => Box::new(Download {
            target: place.path(),
            start: record.start(),
            part: None,
            broke: None,
            is_over: false,
            bytes: Bytes::default(),
            answer,
            pace,
            tell,
            store,
        }),
        Kind::Upload => Box::new(Upload { answer, pace, tell }),
    }
}

#[derive(Default)]
pub(crate) struct Collected(pub(crate) Response);

impl Collected {
    pub(crate) fn add(&mut self, bytes: &[u8]) {
        let room = LONGEST_ANSWER - self.0.body.len().min(LONGEST_ANSWER);
        self.0.body.extend(&bytes[..bytes.len().min(room)]);
    }
}

struct Upload {
    answer: Collected,
    pace: Pace,
    tell: Tell,
}

impl Receive for Upload {
    fn sent(&mut self, done: u64, whole: u64) {
        let whole = Some(whole);
        let bytes = Bytes { done, whole };
        if self.pace.is_time_to_tell(bytes) {
            (self.tell)(Told::Moved(bytes));
        }
    }

    fn head(&mut self, response: Response) {
        self.answer.0 = response;
    }

    fn data(&mut self, bytes: &[u8]) {
        self.answer.add(bytes);
    }

    fn room(&self) -> usize {
        usize::MAX
    }

    fn end(self: Box<Self>, result: Result<()>) {
        let Self {
            answer, mut tell, ..
        } = *self;
        tell(Told::Over(match result {
            Ok(()) => outcome_of(answer.0),
            Err(error) => outcome_of_error(error),
        }));
    }
}

struct Download {
    target: PathBuf,
    start: Start,
    answer: Collected,
    part: Option<File>,
    broke: Option<Error>,
    is_over: bool,
    bytes: Bytes,
    pace: Pace,
    tell: Tell,
    store: Store,
}

// `bytes 500-1233/1234` is the part from 500 on.
fn part_in(response: &Response) -> Option<(u64, Option<u64>)> {
    let range = response.header("Content-Range")?.strip_prefix("bytes ")?;
    let (range, whole) = range.split_once('/')?;
    let (start, _) = range.split_once('-')?;
    Some((start.trim().parse().ok()?, whole.trim().parse().ok()))
}

// A weak tag is of what means the same and may have other bytes, and a file may change twice within the second of
// its answer.
fn version_of(response: &Response) -> Option<String> {
    if let Some(tag) = response.header("ETag") {
        return (!tag.starts_with("W/")).then(|| tag.to_owned());
    }
    let changed = response.header("Last-Modified")?;
    let is_older = response.header("Date").is_some_and(|now| now != changed);
    is_older.then(|| changed.to_owned())
}

fn open_part(store: &Store, id: Id, goes_on: bool) -> io::Result<File> {
    let part = store.part(id);
    if let Some(folder) = part.parent() {
        fs::create_dir_all(folder)?;
    }
    if goes_on {
        OpenOptions::new().append(true).open(part)
    } else {
        File::create(part)
    }
}

impl Download {
    fn finish(&mut self) -> io::Result<()> {
        if let Some(part) = self.part.take() {
            part.sync_all()?;
        }
        move_file(&self.store.part(self.start.id), &self.target)
    }

    fn fail(&mut self, error: &io::Error) {
        self.is_over = true;
        let end = failed("cannot write the file", error);
        (self.tell)(Told::Over(Outcome::Ended(end)));
    }

    fn begin_anew(&mut self) {
        let _it_may_not_be_there = fs::remove_file(self.store.part(self.start.id));
        let told = "the server sent another part than the one asked for";
        self.broke = Some(Error::Other(told.into()));
    }

    fn tell_bytes(&mut self) {
        if self.pace.is_time_to_tell(self.bytes) {
            (self.tell)(Told::Moved(self.bytes));
        }
    }
}

impl Receive for Download {
    fn head(&mut self, mut response: Response) {
        response.body.clear();
        let there = self.store.length_of_part(self.start.id);
        let length = response.header("Content-Length");
        let length = length.and_then(|length| length.trim().parse::<u64>().ok());
        let (done, whole) = match (response.status, part_in(&response)) {
            (PART, Some((from, whole))) if from == there => (from, whole),
            (PART | NO_SUCH_PART, _) => return self.begin_anew(),
            _ => (0, length),
        };
        self.answer.0 = response;
        if !self.answer.0.is_ok() {
            return;
        }
        self.bytes = Bytes { done, whole };
        match open_part(&self.store, self.start.id, done > 0) {
            Ok(part) => self.part = Some(part),
            Err(error) => return self.fail(&error),
        }
        let version = version_of(&self.answer.0);
        self.store.change(self.start, |record| {
            (record.version, record.bytes) = (version, self.bytes);
        });
        self.tell_bytes();
    }

    fn data(&mut self, bytes: &[u8]) {
        if self.is_over {
            return;
        }
        let Some(part) = &mut self.part else {
            return self.answer.add(bytes);
        };
        match part.write_all(bytes) {
            Ok(()) => {
                self.bytes.done += bytes.len() as u64;
                self.tell_bytes();
            }
            Err(error) => self.fail(&error),
        }
    }

    fn room(&self) -> usize {
        usize::MAX
    }

    fn end(mut self: Box<Self>, result: Result<()>) {
        if self.is_over {
            return;
        }
        let is_short = |whole| self.bytes.done < whole;
        let lost = (self.part.is_some() && self.bytes.whole.is_some_and(is_short))
            .then(|| Error::Other("the connection was lost".into()));
        if let Some(error) = self.broke.take().or(result.err()).or(lost) {
            return (self.tell)(Told::Over(outcome_of_error(error)));
        }
        let is_there = self.part.is_some();
        if is_there && let Err(error) = self.finish() {
            return self.fail(&error);
        }
        let answer = std::mem::take(&mut self.answer.0);
        (self.tell)(Told::Over(outcome_of(answer)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn answer(headers: &[(&str, &str)]) -> Response {
        let own = |(name, value): &(&str, &str)| ((*name).to_owned(), (*value).to_owned());
        Response {
            headers: headers.iter().map(own).collect(),
            ..Response::default()
        }
    }

    #[test]
    fn a_file_goes_on_only_if_its_version_says_that_it_is_the_same() {
        let version = |headers: &[(&str, &str)]| version_of(&answer(headers));
        let (noon, later) = (
            "Mon, 28 Dec 2026 12:00:00 GMT",
            "Mon, 28 Dec 2026 12:00:07 GMT",
        );
        assert_eq!(version(&[("ETag", "\"7\"")]).as_deref(), Some("\"7\""));
        assert_eq!(
            version(&[("ETag", "W/\"7\""), ("Last-Modified", noon)]),
            None
        );
        let dated = version(&[("Last-Modified", noon), ("Date", later)]);
        assert_eq!(dated.as_deref(), Some(noon));
        assert_eq!(version(&[("Last-Modified", noon), ("Date", noon)]), None);
        assert_eq!(version(&[("Last-Modified", noon)]), None);
        assert_eq!(version(&[]), None);
    }

    #[test]
    fn a_part_says_where_it_begins() {
        let part = |range| part_in(&answer(&[("Content-Range", range)]));
        assert_eq!(part("bytes 500-1233/1234"), Some((500, Some(1_234))));
        assert_eq!(part("bytes 500-1233/*"), Some((500, None)));
        assert_eq!(part("bytes */1234"), None);
        assert_eq!(part("lines 5-7/9"), None);
    }

    #[test]
    fn a_server_that_is_busy_is_asked_again_when_it_says() {
        let busy = |after| Response {
            status: 503,
            ..answer(&[("Retry-After", after)])
        };
        let wait = |after| match outcome_of(busy(after)) {
            Outcome::Broke(Break { wait, .. }) => wait,
            Outcome::Ended(_) => panic!("it may be back soon"),
        };
        assert_eq!(wait("7"), Some(Duration::from_secs(7)));
        assert_eq!(wait("86400"), Some(LONGEST_WAIT));
        assert_eq!(wait("Mon, 28 Dec 2026 12:00:00 GMT"), None);
        assert!(matches!(outcome_of(answer(&[])), Outcome::Ended(_)));
    }
}
