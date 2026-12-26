//! HTTP requests and WebSockets.

mod mailbox;
mod stream;
mod websocket;

use std::cell::{Cell, RefCell};
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};

pub use aratu_net::websocket::Message;
use aratu_net::{Callback, Receive, RequestHandle, collect, save};
pub use aratu_net::{Error, Method, Request, Response, Result};
pub use stream::ResponseStream;
pub use websocket::{WebSocket, accept_sockets_with};

use crate::{WorkGuard, clock, reply, work_guard};

type Responder = Rc<dyn Fn(&Request) -> Result<Response>>;

struct Unanswered {
    request: Request,
    receiver: Box<dyn Receive>,
    is_cancelled: Arc<AtomicBool>,
}

thread_local! {
    static UNANSWERED: RefCell<Vec<Unanswered>> = const { RefCell::new(Vec::new()) };
    static RESPONDER: RefCell<Option<Responder>> = const { RefCell::new(None) };
    static REACHES_SERVERS: Cell<bool> = const { Cell::new(false) };
}

/// Answers the requests of this thread with `responder`, for tests, once time passes: `advance` or
/// `settle` bring the answer. Without it, every server is unreachable for a headless app.
pub fn respond_with(responder: impl Fn(&Request) -> Result<Response> + 'static) {
    RESPONDER.set(Some(Rc::new(responder)));
}

/// Lets the headless apps of this thread reach real servers, for tests. `Headless::settle` waits for
/// what they answer.
pub fn reach_servers() {
    REACHES_SERVERS.set(true);
}

fn is_offline() -> bool {
    clock::is_overridden() && !REACHES_SERVERS.get()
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

pub(crate) fn send(request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    let has_responder = RESPONDER.with_borrow(Option::is_some);
    if !has_responder && !is_offline() {
        let guard = work_guard();
        return aratu_shell::http()(request, Box::new(Awaited { receiver, guard }));
    }
    if !clock::is_overridden() {
        answer(request, receiver);
        return RequestHandle::done();
    }
    let is_cancelled = Arc::new(AtomicBool::new(false));
    let cancelled = Arc::clone(&is_cancelled);
    UNANSWERED.with_borrow_mut(|unanswered| {
        unanswered.push(Unanswered {
            request,
            receiver,
            is_cancelled,
        });
    });
    RequestHandle::new(|| {}, move || cancelled.store(true, Ordering::Relaxed))
}

pub(crate) fn has_unanswered() -> bool {
    UNANSWERED.with_borrow(|unanswered| !unanswered.is_empty())
}

pub(crate) fn forget_unanswered() {
    UNANSWERED.take();
}

pub(crate) fn answer_all() {
    if !has_unanswered() {
        return;
    }
    let sent = UNANSWERED.take().into_iter();
    for sent in sent.filter(|sent| !sent.is_cancelled.load(Ordering::Relaxed)) {
        answer(sent.request, sent.receiver);
    }
}

fn answer(request: Request, mut receiver: Box<dyn Receive>) {
    let result = match RESPONDER.with_borrow(Clone::clone) {
        Some(responder) => responder(&request),
        None => Err(Error::Unreachable),
    };
    let end = result.map(|mut response| {
        let body = std::mem::take(&mut response.body);
        if response.url.is_empty() {
            response.url = request.url;
        }
        receiver.head(response);
        receiver.data(&body);
    });
    receiver.end(end);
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
