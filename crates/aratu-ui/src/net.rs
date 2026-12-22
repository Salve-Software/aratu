//! HTTP requests.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::task::{Context, Poll};

pub use aratu_net::{Answer, Error, Method, Request, Response};
use aratu_net::{Callback, RequestHandle};

use crate::{Reply, clock, reply};

type Responder = Rc<dyn Fn(&Request) -> Answer>;

thread_local! {
    static RESPONDER: RefCell<Option<Responder>> = const { RefCell::new(None) };
}

/// Has every request of this thread be answered by `answer`, for tests. A headless app asks no
/// server: before this, nobody is there.
pub fn answer_with(answer: impl Fn(&Request) -> Answer + 'static) {
    RESPONDER.set(Some(Rc::new(answer)));
}

pub(crate) fn send(request: Request, hear: Callback) -> RequestHandle {
    let answer = match RESPONDER.with_borrow(Clone::clone) {
        Some(answer) => answer(&request),
        None if clock::is_overridden() => Err(Error::Unreachable),
        None => return aratu_shell::http()(request, hear),
    };
    hear(answer);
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
        answer: Reply<Answer>,
        _sent: RequestHandle,
    },
}

impl Future for Fetch {
    type Output = Answer;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Answer> {
        if let State::Unsent(request) = &mut self.0 {
            let request = request.take().expect("it is sent once");
            let (replier, answer) = reply();
            let sent = send(request, Box::new(move |came| replier.send(came)));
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
