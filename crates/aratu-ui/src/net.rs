//! Requests over HTTP: what is asked, what is answered, and a future that waits for that.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

pub use aratu_net::{Answer, Error, Method, Request, Response};
use aratu_net::{Callback, RequestHandle};

use crate::{Reply, clock, reply};

/// What answers requests in the place of the servers they are for.
type Stand = Rc<dyn Fn(&Request) -> Answer>;

thread_local! {
    static STAND: RefCell<Option<Stand>> = const { RefCell::new(None) };
}

/// Has every request of this thread be answered by `answer`, for tests. A headless app asks no
/// server: before this, nobody is there.
pub fn answer_with(answer: impl Fn(&Request) -> Answer + 'static) {
    STAND.set(Some(Rc::new(answer)));
}

/// Sends a request, and has the answer heard on whatever thread it comes.
pub(crate) fn send(request: Request, hear: Callback) -> RequestHandle {
    let answer = match STAND.with_borrow(Clone::clone) {
        Some(answer) => answer(&request),
        None if clock::is_told() => Err(Error::Unreachable),
        None => return aratu_shell::http()(request, hear),
    };
    hear(answer);
    RequestHandle::done()
}

/// Asks a server, through the HTTP of the system: an address, or a `Request` for more than to get
/// what is there. Nothing is sent before it is awaited, and dropping it gives the request up.
///
/// On Android the app has to have the `INTERNET` permission. Both phones refuse addresses that are
/// not `https` unless the app is made to say otherwise.
pub fn fetch(request: impl Into<Request>) -> Fetch {
    Fetch(State::Asked(Some(request.into())))
}

/// What `fetch` gives.
#[must_use = "nothing is sent before it is awaited"]
pub struct Fetch(State);

enum State {
    Asked(Option<Request>),
    Sent {
        answer: Reply<Answer>,
        _sent: RequestHandle,
    },
}

impl Future for Fetch {
    type Output = Answer;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Answer> {
        if let State::Asked(request) = &mut self.0 {
            let request = request.take().expect("it is sent once");
            let (replier, answer) = reply();
            let sent = send(request, Box::new(move |came| replier.give(came)));
            self.0 = State::Sent {
                answer,
                _sent: sent,
            };
        }
        let State::Sent { answer, .. } = &mut self.0 else {
            return Poll::Pending;
        };
        let nobody = || Err(Error::Broken("nobody answers".into()));
        Pin::new(answer)
            .poll(cx)
            .map(|answer| answer.unwrap_or_else(nobody))
    }
}
