//! The transfers of an app on an iPhone. The system carries them by a background session, also while the app is
//! out of sight and after it has ended.

use std::collections::HashMap;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::PathBuf;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};
use std::time::Duration;

use aratu_metal::net::{background, head_of, to_error, url_request};
use aratu_ui::net::{Error, Response};
use aratu_ui::{ReplySender, Sender};
use block2::RcBlock;
use dispatch2::{DispatchQueue, DispatchRetained};
use objc2::rc::Retained;
use objc2::runtime::{NSObject, NSObjectProtocol, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{
    NSArray, NSData, NSDate, NSError, NSHTTPCookieAcceptPolicy, NSHTTPURLResponse, NSString, NSURL,
    NSURLSession, NSURLSessionConfiguration, NSURLSessionDataDelegate, NSURLSessionDataTask,
    NSURLSessionDelegate, NSURLSessionDownloadDelegate, NSURLSessionDownloadTask,
    NSURLSessionDownloadTaskResumeData, NSURLSessionTask, NSURLSessionTaskDelegate,
};

use crate::Bytes;
use crate::center::{News, Step};
use crate::engine::{Break, Collected, Outcome, Pace, outcome_of, outcome_of_error};
use crate::label::Label;
use crate::patience::Patience;
use crate::record::{End, Id, Kind, Record, Start, Terms};
use crate::store::{Store, failed, move_file};

const NAME: &str = "dev.aratu.transfers";

type Task = NSURLSessionTask;

static LISTENERS: Mutex<Vec<Sender<News>>> = Mutex::new(Vec::new());

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[derive(Default)]
struct Open {
    answer: Collected,
    pace: Pace,
}

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses, and `Delegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = Mutex<HashMap<usize, Open>>]
    struct Delegate;

    // SAFETY: the protocol asks nothing.
    unsafe impl NSObjectProtocol for Delegate {}

    // SAFETY: the method has the signature of the protocol.
    unsafe impl NSURLSessionDelegate for Delegate {
        #[unsafe(method(URLSessionDidFinishEventsForBackgroundURLSession:))]
        fn did_tell_all(&self, _session: &NSURLSession) {
            background::all_was_told();
        }
    }

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSURLSessionTaskDelegate for Delegate {
        #[unsafe(method(URLSession:task:didSendBodyData:totalBytesSent:totalBytesExpectedToSend:))]
        fn did_send(
            &self,
            _session: &NSURLSession,
            task: &Task,
            _bytes: i64,
            sent: i64,
            whole: i64,
        ) {
            self.moved(task, sent, whole);
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn did_complete(&self, _session: &NSURLSession, task: &Task, error: Option<&NSError>) {
            self.over(task, error);
        }
    }

    // SAFETY: the method has the signature of the protocol.
    unsafe impl NSURLSessionDataDelegate for Delegate {
        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn did_receive(&self, _session: &NSURLSession, task: &NSURLSessionDataTask, data: &NSData) {
            let mut open = lock(self.ivars());
            let open = open.entry(task.taskIdentifier()).or_default();
            open.answer.add(&data.to_vec());
        }
    }

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSURLSessionDownloadDelegate for Delegate {
        #[unsafe(method(URLSession:downloadTask:didFinishDownloadingToURL:))]
        fn did_bring(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionDownloadTask,
            place: &NSURL,
        ) {
            file_came(task, place);
        }

        #[unsafe(method(URLSession:downloadTask:didWriteData:totalBytesWritten:totalBytesExpectedToWrite:))]
        fn did_write(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionDownloadTask,
            _bytes: i64,
            written: i64,
            whole: i64,
        ) {
            self.moved(task, written, whole);
        }

        #[unsafe(method(URLSession:downloadTask:didResumeAtOffset:expectedTotalBytes:))]
        fn did_go_on(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionDownloadTask,
            there: i64,
            whole: i64,
        ) {
            self.moved(task, there, whole);
        }
    }
);

fn label_of(task: &Task) -> Option<Label> {
    Label::read(&task.taskDescription()?.to_string())
}

fn bytes(done: i64, whole: i64) -> Bytes {
    Bytes {
        done: u64::try_from(done).unwrap_or(0),
        whole: u64::try_from(whole).ok().filter(|whole| *whole > 0),
    }
}

fn head_of_answer(task: &Task) -> Response {
    let response = task.response();
    let response = response.and_then(|response| response.downcast::<NSHTTPURLResponse>().ok());
    response.map_or_else(Response::default, |response| head_of(&response))
}

fn tell(start: Start, step: Step) {
    let mut listeners = lock(&LISTENERS);
    listeners.retain(Sender::is_heard);
    for listener in &*listeners {
        let step = step.clone();
        listener.send(News { start, step });
    }
}

impl Delegate {
    fn moved(&self, task: &Task, done: i64, whole: i64) {
        let bytes = bytes(done, whole);
        let mut open = lock(self.ivars());
        let open = open.entry(task.taskIdentifier()).or_default();
        if open.pace.is_time_to_tell(bytes)
            && let Some(label) = label_of(task)
        {
            tell(label.start, Step::Moved(bytes));
        }
    }

    fn over(&self, task: &Task, error: Option<&NSError>) {
        let open = lock(self.ivars()).remove(&task.taskIdentifier());
        let Some((label, record)) = under_way(task) else {
            return;
        };
        let is_download = matches!(record.kind, Kind::Download(_));
        let outcome = match error {
            None if is_download => return,
            None => {
                let mut answer = head_of_answer(task);
                answer.body = open.unwrap_or_default().answer.0.body;
                outcome_of(answer)
            }
            Some(error) => {
                if is_download {
                    let data = error.userInfo();
                    // SAFETY: the key is a text of the system.
                    let data = data.objectForKey(unsafe { NSURLSessionDownloadTaskResumeData });
                    let data = data.and_then(|data| data.downcast::<NSData>().ok());
                    keep_part(task, label.start, data.as_deref());
                }
                outcome_of_error(to_error(error))
            }
        };
        settle(
            &record,
            label,
            bytes(task.countOfBytesReceived(), 0).done,
            outcome,
        );
    }
}

fn under_way(task: &Task) -> Option<(Label, Record)> {
    let label = label_of(task)?;
    Some((label, Store::of_this_app().under_way(label.start)?))
}

fn keep_part(task: &Task, start: Start, data: Option<&NSData>) {
    let store = Store::of_this_app();
    let part = store.part(start.id);
    let kept = match data {
        Some(data) => fs::write(part, data.to_vec()),
        None => Err(io::ErrorKind::NotFound.into()),
    };
    let there = bytes(
        task.countOfBytesReceived(),
        task.countOfBytesExpectedToReceive(),
    );
    let there = kept.map_or_else(|_| Bytes::default(), |()| there);
    store.change(start, |record| record.bytes = there);
}

// The system deletes the file as this returns.
fn file_came(task: &NSURLSessionDownloadTask, place: &NSURL) {
    let Some((label, record)) = under_way(task) else {
        return;
    };
    let from = place.path().map(|path| PathBuf::from(path.to_string()));
    let (Kind::Download(to), Some(from)) = (&record.kind, from) else {
        return;
    };
    let mut answer = head_of_answer(task);
    let outcome = if answer.is_ok() {
        match move_file(&from, &to.path()) {
            Ok(()) => outcome_of(answer),
            Err(error) => Outcome::Ended(failed("cannot write the file", &error)),
        }
    } else if label.was_there > 0 {
        return begin_anew(&record, label.start);
    } else {
        let mut said = Collected::default();
        let read = File::open(from).and_then(|mut file| {
            let mut part = vec![0; 64 << 10];
            loop {
                match file.read(&mut part)? {
                    0 => return Ok(()),
                    count => said.add(&part[..count]),
                }
            }
        });
        drop(read);
        answer.body = said.0.body;
        outcome_of(answer)
    };
    settle(&record, label, 0, outcome);
}

fn begin_anew(record: &Record, start: Start) {
    go(record, Label::new(start), Duration::ZERO);
}

fn settle(record: &Record, label: Label, received: u64, outcome: Outcome) {
    let Break { why, wait } = match outcome {
        Outcome::Broke(broke) => broke,
        Outcome::Ended(end) => return finish(label.start, end),
    };
    let has_moved = received > label.was_there;
    let mut patience = Patience(if has_moved { 0 } else { label.breaks });
    let Some(pause) = patience.pause() else {
        return finish(label.start, why);
    };
    tell(label.start, Step::Waits);
    let breaks = patience.0;
    let label = Label { breaks, ..label };
    go(record, label, pause.max(wait.unwrap_or_default()));
}

fn finish(start: Start, end: End) {
    Store::of_this_app().end(start, &end);
    tell(start, Step::Ended(end));
}

fn go(record: &Record, label: Label, wait: Duration) {
    let store = Store::of_this_app();
    let (task, was_there) = match task_for(&store, record) {
        Ok(task) => task,
        Err(end) => return finish(label.start, end),
    };
    let label = Label { was_there, ..label };
    task.setTaskDescription(Some(&NSString::from_str(&label.text())));
    if !wait.is_zero() {
        let date = NSDate::dateWithTimeIntervalSinceNow(wait.as_secs_f64());
        task.setEarliestBeginDate(Some(&date));
    }
    task.resume();
}

fn task_for(store: &Store, record: &Record) -> Result<(Retained<Task>, u64), End> {
    let request = record.asked.request();
    let request = if record.kind == Kind::Upload {
        request
    } else {
        request.header("Accept-Encoding", "identity")
    };
    let Some(url_request) = url_request(&request) else {
        return Err(End::Failed(Error::InvalidUrl(request.url)));
    };
    url_request.setAllowsExpensiveNetworkAccess(!record.is_unmetered);
    if record.kind == Kind::Upload {
        let task = body_of(store, record).map_err(|error| failed("cannot read the file", &error));
        let file = NSURL::fileURLWithPath(&NSString::from_str(&task?.to_string_lossy()));
        let task = session().uploadTaskWithRequest_fromFile(&url_request, &file);
        return Ok((Retained::into_super(Retained::into_super(task)), 0));
    }
    let part = store.part(record.id());
    let data = fs::read(&part).unwrap_or_default();
    let _it_may_not_be_there = fs::remove_file(part);
    let (task, was_there) = if data.is_empty() {
        (session().downloadTaskWithRequest(&url_request), 0)
    } else {
        let data = NSData::with_bytes(&data);
        let task = session().downloadTaskWithResumeData(&data);
        (task, record.bytes.done.max(1))
    };
    Ok((Retained::into_super(task), was_there))
}

// The system ends an app that has it send a file which is not there.
fn body_of(store: &Store, record: &Record) -> io::Result<PathBuf> {
    let Some(body) = &record.asked.body else {
        let nothing = store.body(record.id());
        fs::write(&nothing, [])?;
        return Ok(nothing);
    };
    File::open(body.path())?;
    Ok(body.path())
}

fn session() -> &'static NSURLSession {
    static SESSION: OnceLock<Retained<NSURLSession>> = OnceLock::new();
    SESSION.get_or_init(|| {
        let name = NSString::from_str(NAME);
        let settings =
            NSURLSessionConfiguration::backgroundSessionConfigurationWithIdentifier(&name);
        settings.setHTTPShouldSetCookies(false);
        settings.setHTTPCookieAcceptPolicy(NSHTTPCookieAcceptPolicy::Never);
        let delegate = Delegate::alloc().set_ivars(Mutex::default());
        // SAFETY: `init` of `NSObject`, and the session gets a queue of its own.
        unsafe {
            let delegate: Retained<Delegate> = msg_send![super(delegate), init];
            NSURLSession::sessionWithConfiguration_delegate_delegateQueue(
                &settings,
                Some(ProtocolObject::from_ref(&*delegate)),
                None,
            )
        }
    })
}

// To open the session takes longer than some frames.
fn away_from_the_screen(act: impl FnOnce() + Send + 'static) {
    static QUEUE: OnceLock<DispatchRetained<DispatchQueue>> = OnceLock::new();
    let queue = QUEUE.get_or_init(|| DispatchQueue::new("aratu-transfers", None));
    queue.exec_async(act);
}

fn with_tasks_of(id: Id, act: impl Fn(Vec<Retained<Task>>) + 'static) {
    let act = RcBlock::new(move |tasks: NonNull<NSArray<Task>>| {
        // SAFETY: the tasks are there during the call.
        let tasks = unsafe { tasks.as_ref() }.iter();
        let is_own =
            |task: &Retained<Task>| label_of(task).is_some_and(|label| label.start.id == id);
        act(tasks.filter(is_own).collect());
    });
    // SAFETY: the session calls it once, on its queue.
    unsafe { session().getAllTasksWithCompletionHandler(&act) };
}

pub(crate) fn prepare() {
    background::on_news(NAME, || {
        away_from_the_screen(|| {
            session();
        });
    });
}

pub(crate) fn listen(words: Sender<News>) {
    lock(&LISTENERS).push(words);
}

pub(crate) fn network_changed(_is_there: bool) {}

pub(crate) fn tidy(_terms: Terms) {}

pub(crate) fn begin(record: &Record) {
    let start = record.start();
    away_from_the_screen(move || go_on(start));
}

fn go_on(start: Start) {
    with_tasks_of(start.id, move |tasks| {
        let is_own =
            |task: &&Retained<Task>| label_of(task).is_some_and(|label| label.start == start);
        if let Some(task) = tasks.iter().find(is_own) {
            let there = bytes(
                task.countOfBytesReceived().max(task.countOfBytesSent()),
                task.countOfBytesExpectedToReceive()
                    .max(task.countOfBytesExpectedToSend()),
            );
            return tell(start, Step::Moved(there));
        }
        if let Some(record) = Store::of_this_app().under_way(start) {
            begin_anew(&record, start);
        }
    });
}

pub(crate) fn halt(id: Id, over: ReplySender<()>) {
    away_from_the_screen(move || cancel(id, over));
}

// Who waits is told once what was there is kept, as the last of these lets go of it.
fn cancel(id: Id, over: ReplySender<()>) {
    let over = Arc::new(over);
    with_tasks_of(id, move |tasks| {
        for task in tasks {
            let Some(label) = label_of(&task) else {
                continue;
            };
            let Some(download) = task.downcast_ref::<NSURLSessionDownloadTask>() else {
                task.cancel();
                continue;
            };
            let (over, own) = (Arc::clone(&over), task.clone());
            let keep = RcBlock::new(move |data: *mut NSData| {
                let _until_it_is_kept = &over;
                // SAFETY: the data is there during the call, or it is nil.
                keep_part(&own, label.start, unsafe { data.as_ref() });
            });
            // SAFETY: the system calls it once, on a queue of its own.
            unsafe { download.cancelByProducingResumeData(&keep) };
        }
    });
}
