//! HTTP requests and WebSockets.

mod mailbox;
mod stream;
mod websocket;

use std::cell::RefCell;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

pub use aratu_net::websocket::Message;
use aratu_net::{Callback, Receive, RequestHandle, collect, save};
pub use aratu_net::{Error, Method, Request, Response, Result};
pub use stream::ResponseStream;
pub use websocket::{WebSocket, accept_sockets_with};

use crate::{clock, reply};

type Responder = Rc<dyn Fn(&Request) -> Result<Response>>;

thread_local! {
    static RESPONDER: RefCell<Option<Responder>> = const { RefCell::new(None) };
}

/// Answers the requests of this thread with `responder`, for tests. Without it, every server is
/// unreachable for a headless app.
pub fn respond_with(responder: impl Fn(&Request) -> Result<Response> + 'static) {
    RESPONDER.set(Some(Rc::new(responder)));
}

pub(crate) fn send(request: Request, mut receiver: Box<dyn Receive>) -> RequestHandle {
    let result = match RESPONDER.with_borrow(Clone::clone) {
        Some(responder) => responder(&request),
        None if clock::is_overridden() => Err(Error::Unreachable),
        None => return aratu_shell::http()(request, receiver),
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
    RequestHandle::done()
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
