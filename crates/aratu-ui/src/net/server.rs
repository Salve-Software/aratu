//! The servers of a test, which answer the requests of its app as time passes.

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::mem;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use aratu_net::{Error, Receive, Request, RequestHandle, Response, Result};

use super::{network, retry};
use crate::of_tests::OfTests;
use crate::{Sender, clock, listen, unowned};

type Asking = (Request, Box<dyn Receive>);
type Responder = Rc<dyn Fn(&Request) -> Result<Response>>;
type OnceResponder = Box<dyn FnOnce(&Request) -> Result<Response>>;

struct Asker {
    receiver: Box<dyn Receive>,
    due: Instant,
    upload: Option<Upload>,
    has_given_up: Arc<AtomicBool>,
}

// The body takes all of the delay, so that a test sees any part of it.
#[derive(Clone, Copy)]
struct Upload {
    length: u64,
    began: Instant,
    delay: Duration,
}

struct Sent {
    asker: Asker,
    request: Request,
    once: Option<OnceResponder>,
    is_answered_late: bool,
}

struct Answer {
    asker: Asker,
    result: Result<Response>,
}

struct TestServer {
    responder: Option<Responder>,
    delay: Duration,
    more_delay: Duration,
    next: VecDeque<OnceResponder>,
    asked: Vec<Request>,
    sent: Vec<Sent>,
    answers: Vec<Answer>,
}

static ARE_RESPONDERS_SET: OfTests = OfTests::new();

thread_local! {
    static HAS_RESPONDER: Cell<bool> = const { Cell::new(false) };
    static SERVER: RefCell<TestServer> = const { RefCell::new(TestServer::UNREACHABLE) };
    static REACHES_SERVERS: Cell<bool> = const { Cell::new(false) };
    static SERVER_ELSEWHERE: RefCell<Option<Sender<Asking>>> = const { RefCell::new(None) };
}

/// Answers the requests of this thread with `responder`, for tests, once time passes: `advance` or
/// `settle` bring the answer. Without it, every server is unreachable for a headless app.
pub fn respond_with(responder: impl Fn(&Request) -> Result<Response> + 'static) {
    respond_after(Duration::ZERO, responder);
}

/// Answers each request as `respond_with` does, but `delay` after it was sent, for tests of what an app
/// shows while it waits. One whose `timeout` is over by then fails with `Error::TimedOut`.
pub fn respond_after(delay: Duration, responder: impl Fn(&Request) -> Result<Response> + 'static) {
    note_responder();
    SERVER.with_borrow_mut(|server| {
        server.responder = Some(Rc::new(responder));
        server.delay = delay;
    });
}

/// Answers only the next request with `responder`, for tests, such as one that fails before the others
/// work. Each call adds one more, and after them `respond_with` or `respond_after` answers again.
pub fn respond_once(responder: impl FnOnce(&Request) -> Result<Response> + 'static) {
    note_responder();
    SERVER.with_borrow_mut(|server| server.next.push_back(Box::new(responder)));
}

fn note_responder() {
    ARE_RESPONDERS_SET.turn_on();
    HAS_RESPONDER.set(true);
}

/// Brings each answer of the server of a test `delay` later, whichever function gives it, for tests of what
/// an app shows while it waits. It counts for what is asked from then on.
pub fn delay_answers(delay: Duration) {
    SERVER.with_borrow_mut(|server| server.more_delay = delay);
}

/// Returns whether a test answers for the servers of its app.
#[doc(hidden)]
pub fn has_responder() -> bool {
    SERVER.with_borrow(|server| server.responder.is_some())
}

/// Returns what the server of a test answers to a request that no app sent.
#[doc(hidden)]
pub fn ask_responder(request: &Request) -> Option<Result<Response>> {
    let responder = SERVER.with_borrow(|server| server.responder.clone())?;
    Some(responder(request))
}

/// Returns the requests that the server of a test got since this was last called.
#[doc(hidden)]
pub fn take_asked() -> Vec<Request> {
    SERVER.with_borrow_mut(|server| mem::take(&mut server.asked))
}

/// Lets the headless apps of this thread reach real servers, for tests. `Headless::settle` waits for
/// what they answer.
pub fn reach_servers() {
    REACHES_SERVERS.set(true);
}

pub(super) fn is_offline() -> bool {
    clock::is_overridden() && (!REACHES_SERVERS.get() || network::is_lost())
}

pub(super) fn is_asked() -> bool {
    ARE_RESPONDERS_SET.is_on() && HAS_RESPONDER.get() || is_offline()
}

impl Upload {
    fn sent_by(self, now: Instant) -> u64 {
        let gone = now.saturating_duration_since(self.began);
        if gone >= self.delay {
            self.length
        } else {
            (self.length as f64 * gone.div_duration_f64(self.delay)) as u64
        }
    }
}

impl Asker {
    fn is_waiting(&self) -> bool {
        !self.has_given_up.load(Ordering::Relaxed)
    }

    fn send_on(&mut self, now: Instant) {
        if let Some(upload) = self.upload {
            self.receiver.sent(upload.sent_by(now), upload.length);
        }
    }
}

impl Sent {
    // The server knows of a request long before a slow answer, also if nobody waits for that.
    fn arrive(self) -> Answer {
        let (asker, request) = (self.asker, self.request);
        let responder = SERVER.with_borrow(|server| server.responder.clone());
        let mut result = match (self.once, responder) {
            (Some(once), _) => once(&request),
            (None, Some(responder)) => responder(&request),
            (None, None) => Err(Error::Unreachable),
        };
        if self.is_answered_late {
            result = Err(Error::TimedOut);
        }
        if let Ok(response) = &mut result
            && response.url.is_empty()
        {
            response.url = request.url;
        }
        Answer { asker, result }
    }
}

impl Answer {
    fn error(asker: Asker, error: Error) -> Self {
        let due = clock::now();
        Self {
            asker: Asker {
                due,
                upload: None,
                ..asker
            },
            result: Err(error),
        }
    }

    fn deliver(self) {
        let mut receiver = self.asker.receiver;
        let end = self.result.map(|mut response| {
            let body = mem::take(&mut response.body);
            receiver.head(response);
            receiver.data(&body);
        });
        receiver.end(end);
    }
}

impl TestServer {
    const UNREACHABLE: Self = Self {
        responder: None,
        delay: Duration::ZERO,
        more_delay: Duration::ZERO,
        next: VecDeque::new(),
        asked: Vec::new(),
        sent: Vec::new(),
        answers: Vec::new(),
    };

    fn take(&mut self, request: Request, asker: Asker) -> Sent {
        let (delay, now) = (self.delay + self.more_delay, clock::now());
        let upload = Upload {
            length: request.body.len() as u64,
            began: now,
            delay,
        };
        self.asked.push(request.clone());
        Sent {
            asker: Asker {
                due: now + delay.min(request.timeout),
                upload: Some(upload).filter(|upload| upload.length > 0),
                ..asker
            },
            once: self.next.pop_front(),
            is_answered_late: delay >= request.timeout,
            request,
        }
    }
}

pub(crate) fn for_other_threads() -> Sender<Asking> {
    let mut asked = Vec::new();
    unowned(|| listen(move |(request, receiver)| asked.push(super::send(request, receiver))))
}

pub(crate) fn ask_elsewhere(server: Option<Sender<Asking>>) {
    SERVER_ELSEWHERE.set(server);
}

pub(super) fn send(request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    if let Some(server) = SERVER_ELSEWHERE.with_borrow(Clone::clone) {
        server.send((request, receiver));
        return RequestHandle::done();
    }
    let asker = Asker {
        receiver,
        due: clock::now(),
        upload: None,
        has_given_up: Arc::default(),
    };
    let has_given_up = Arc::clone(&asker.has_given_up);
    let request = request.with_whole_body();
    let request = request.and_then(|request| {
        let is_lost = network::is_lost();
        (!is_lost).then_some(request).ok_or(Error::Unreachable)
    });
    match request {
        Err(error) => {
            let refused = Answer::error(asker, error);
            if !clock::is_overridden() {
                refused.deliver();
                return RequestHandle::done();
            }
            SERVER.with_borrow_mut(|server| server.answers.push(refused));
        }
        Ok(request) => {
            let sent = SERVER.with_borrow_mut(|server| server.take(request, asker));
            if !clock::is_overridden() {
                sent.arrive().deliver();
                return RequestHandle::done();
            }
            SERVER.with_borrow_mut(|server| server.sent.push(sent));
        }
    }
    RequestHandle::new(|| {}, move || has_given_up.store(true, Ordering::Relaxed))
}

pub(super) fn connection_lost() -> Error {
    Error::Other("the connection was lost".into())
}

pub(super) fn lose_connections() {
    let (sent, answers) = take_unanswered();
    let on_their_way = sent.into_iter().map(|sent| sent.asker);
    let askers = on_their_way.chain(answers.into_iter().map(|answer| answer.asker));
    let lost: Vec<Answer> = askers
        .map(|asker| Answer::error(asker, connection_lost()))
        .collect();
    SERVER.with_borrow_mut(|server| server.answers = lost);
}

pub(crate) fn has_unanswered() -> bool {
    SERVER.with_borrow(|server| {
        let sent = server.sent.iter().map(|sent| &sent.asker);
        let mut askers = sent.chain(server.answers.iter().map(|answer| &answer.asker));
        askers.any(Asker::is_waiting)
    }) || retry::is_any_pausing()
}

fn take_unanswered() -> (Vec<Sent>, Vec<Answer>) {
    let take =
        |server: &mut TestServer| (mem::take(&mut server.sent), mem::take(&mut server.answers));
    SERVER.with_borrow_mut(take)
}

pub(crate) fn forget_unanswered() {
    drop(take_unanswered());
}

pub(crate) fn answer_due() {
    let has_none = |server: &TestServer| server.sent.is_empty() && server.answers.is_empty();
    if SERVER.with_borrow(has_none) {
        return;
    }
    let (sent, mut answers) = take_unanswered();
    let sent = sent.into_iter().filter(|sent| sent.asker.is_waiting());
    answers.extend(sent.map(Sent::arrive));
    answers.retain(|answer| answer.asker.is_waiting());
    let now = clock::now();
    for answer in &mut answers {
        answer.asker.send_on(now);
    }
    let is_due = |answer: &mut Answer| answer.asker.due <= now;
    let mut due: Vec<Answer> = answers.extract_if(.., is_due).collect();
    SERVER.with_borrow_mut(|server| server.answers.append(&mut answers));
    due.sort_by_key(|answer| answer.asker.due);
    let awaited = due.into_iter().filter(|answer| answer.asker.is_waiting());
    awaited.for_each(Answer::deliver);
}
