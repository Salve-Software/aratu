//! HTTP requests.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

use aratu_net::{Callback, RequestHandle};
pub use aratu_net::{Error, Method, Request, Response, Result};

use crate::{Reply, clock, reply};

type Responder = Rc<dyn Fn(&Request) -> Result<Response>>;

thread_local! {
    static RESPONDER: RefCell<Option<Responder>> = const { RefCell::new(None) };
}

/// Answers the requests of this thread with `responder`, for tests. Without it, every server is
/// unreachable for a headless app.
pub fn respond_with(responder: impl Fn(&Request) -> Result<Response> + 'static) {
    RESPONDER.set(Some(Rc::new(responder)));
}

pub(crate) fn send(request: Request, callback: Callback) -> RequestHandle {
    let result = match RESPONDER.with_borrow(Clone::clone) {
        Some(responder) => responder(&request),
        None if clock::is_overridden() => Err(Error::Unreachable),
        None => return aratu_shell::http()(request, callback),
    };
    callback(result);
    RequestHandle::done()
}

/// Sends an HTTP request when awaited; dropping the future cancels it. On Android the app needs the
/// `INTERNET` permission.
pub fn fetch(request: impl Into<Request>) -> Fetch {
    Fetch(State::Unsent(Some(request.into())))
}

/// The future of a `fetch` call.
#[must_use = "nothing is sent before it is awaited"]
pub struct Fetch(State);

enum State {
    Unsent(Option<Request>),
    Sent {
        response: Reply<Result<Response>>,
        _handle: RequestHandle,
    },
}

impl Future for Fetch {
    type Output = Result<Response>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let State::Unsent(request) = &mut self.0 {
            let request = request.take().expect("it is sent once");
            let (sender, response) = reply();
            let handle = send(request, Box::new(move |result| sender.send(result)));
            self.0 = State::Sent {
                response,
                _handle: handle,
            };
        }
        let State::Sent { response, .. } = &mut self.0 else {
            return Poll::Pending;
        };
        let dropped = || Err(Error::Other("the callback was dropped".into()));
        Pin::new(response)
            .poll(cx)
            .map(|result| result.unwrap_or_else(dropped))
    }
}
