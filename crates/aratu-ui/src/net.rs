//! HTTP requests and WebSockets.

mod mailbox;
mod stream;
mod websocket;

use std::cell::{Cell, RefCell};
use std::collections::VecDeque;
use std::future::Future;
use std::mem;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};
use std::time::{Duration, Instant};

pub use aratu_net::websocket::Message;
use aratu_net::{Callback, Receive, RequestHandle, collect, save};
pub use aratu_net::{Error, Method, Request, Response, Result, encoded};
pub use stream::ResponseStream;
pub use websocket::{WebSocket, accept_sockets_with};

use crate::{WorkGuard, clock, reply, work_guard};

type Responder = Rc<dyn Fn(&Request) -> Result<Response>>;
type OnceResponder = Box<dyn FnOnce(&Request) -> Result<Response>>;

struct Asker {
    receiver: Box<dyn Receive>,
    due: Instant,
    has_given_up: Arc<AtomicBool>,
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

thread_local! {
    static HAS_RESPONDER: Cell<bool> = const { Cell::new(false) };
    static SERVER: RefCell<TestServer> = const { RefCell::new(TestServer::UNREACHABLE) };
    static REACHES_SERVERS: Cell<bool> = const { Cell::new(false) };
}

/// Answers the requests of this thread with `responder`, for tests, once time passes: `advance` or
/// `settle` bring the answer. Without it, every server is unreachable for a headless app.
pub fn respond_with(responder: impl Fn(&Request) -> Result<Response> + 'static) {
    respond_after(Duration::ZERO, responder);
}

/// Answers each request as `respond_with` does, but `delay` after it was sent, for tests of what an app
/// shows while it waits. One whose `timeout` is over by then fails with `Error::TimedOut`.
pub fn respond_after(delay: Duration, responder: impl Fn(&Request) -> Result<Response> + 'static) {
    HAS_RESPONDER.set(true);
    SERVER.with_borrow_mut(|server| {
        server.responder = Some(Rc::new(responder));
        server.delay = delay;
    });
}

/// Answers only the next request with `responder`, for tests, such as one that fails before the others
/// work. Each call adds one more, and after them `respond_with` or `respond_after` answers again.
pub fn respond_once(responder: impl FnOnce(&Request) -> Result<Response> + 'static) {
    HAS_RESPONDER.set(true);
    SERVER.with_borrow_mut(|server| server.next.push_back(Box::new(responder)));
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

fn is_offline() -> bool {
    clock::is_overridden() && !REACHES_SERVERS.get()
}

impl Asker {
    fn is_waiting(&self) -> bool {
        !self.has_given_up.load(Ordering::Relaxed)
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

    fn take(&mut self, request: Request, receiver: Box<dyn Receive>) -> Sent {
        let delay = self.delay + self.more_delay;
        let asker = Asker {
            receiver,
            due: clock::now() + delay.min(request.timeout),
            has_given_up: Arc::default(),
        };
        self.asked.push(request.clone());
        Sent {
            asker,
            once: self.next.pop_front(),
            is_answered_late: delay >= request.timeout,
            request,
        }
    }
}

struct Awaited {
    receiver: Box<dyn Receive>,
    guard: WorkGuard,
}

impl Receive for Awaited {
    fn head(&mut self, response: Response) {
        self.receiver.head(response);
    }

    fn data(&mut self, bytes: &[u8]) {
        self.receiver.data(bytes);
    }

    fn room(&self) -> usize {
        self.receiver.room()
    }

    fn end(self: Box<Self>, result: Result<()>) {
        let Self { receiver, guard } = *self;
        receiver.end(result);
        drop(guard);
    }
}

// Only tests write what this asks first, so the linker leaves their server out of an app.
pub(crate) fn send(request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    if !HAS_RESPONDER.get() && !is_offline() {
        let guard = work_guard();
        return aratu_shell::http()(request, Box::new(Awaited { receiver, guard }));
    }
    let sent = SERVER.with_borrow_mut(|server| server.take(request, receiver));
    if !clock::is_overridden() {
        sent.arrive().deliver();
        return RequestHandle::done();
    }
    let has_given_up = Arc::clone(&sent.asker.has_given_up);
    SERVER.with_borrow_mut(|server| server.sent.push(sent));
    RequestHandle::new(|| {}, move || has_given_up.store(true, Ordering::Relaxed))
}

pub(crate) fn has_unanswered() -> bool {
    SERVER.with_borrow(|server| {
        let sent = server.sent.iter().map(|sent| &sent.asker);
        let mut askers = sent.chain(server.answers.iter().map(|answer| &answer.asker));
        askers.any(Asker::is_waiting)
    })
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
    let is_due = |answer: &mut Answer| answer.asker.due <= now;
    let mut due: Vec<Answer> = answers.extract_if(.., is_due).collect();
    SERVER.with_borrow_mut(|server| server.answers.append(&mut answers));
    due.sort_by_key(|answer| answer.asker.due);
    let awaited = due.into_iter().filter(|answer| answer.asker.is_waiting());
    awaited.for_each(Answer::deliver);
}

async fn whole(
    request: Request,
    receiver: impl FnOnce(Callback) -> Box<dyn Receive>,
) -> Result<Response> {
    let (sender, response) = reply();
    let callback = Box::new(move |result| sender.send(result));
    let _handle = send(request, receiver(callback));
    let dropped = || Err(Error::Other("the callback was dropped".into()));
    response.await.unwrap_or_else(dropped)
}

/// Sends an HTTP request when awaited; dropping the future cancels it. On Android the app needs the
/// `INTERNET` permission.
pub fn fetch(request: impl Into<Request>) -> Fetch {
    Fetch {
        unsent: Some(request.into()),
        response: None,
    }
}

/// The future of a `fetch` call.
#[must_use = "nothing is sent before it is awaited"]
pub struct Fetch {
    unsent: Option<Request>,
    response: Option<Pin<Box<dyn Future<Output = Result<Response>>>>>,
}

impl Fetch {
    fn into_request(self) -> Result<Request> {
        let sent = || Error::Other("the request was sent already".into());
        self.unsent.ok_or_else(sent)
    }

    /// Writes the body of a successful response to a file, which appears once it is complete. The
    /// response comes without it.
    pub async fn save_to(self, file: impl Into<PathBuf>) -> Result<Response> {
        let file = file.into();
        whole(self.into_request()?, |callback| save(file, callback)).await
    }

    /// Returns the response as soon as it begins, to read its body as it arrives.
    pub async fn stream(self) -> Result<ResponseStream> {
        ResponseStream::open(self.into_request()?).await
    }
}

impl Future for Fetch {
    type Output = Result<Response>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some(request) = self.unsent.take() {
            self.response = Some(Box::pin(whole(request, collect)));
        }
        match &mut self.response {
            Some(response) => response.as_mut().poll(cx),
            None => Poll::Pending,
        }
    }
}
