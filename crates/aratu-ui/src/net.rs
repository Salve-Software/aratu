//! Requests over HTTP: what is asked, what is answered, and a future that waits for that.

use std::cell::RefCell;
use std::future::Future;
use std::pin::Pin;
use std::rc::Rc;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::task::{Context, Poll, Waker};

pub use aratu_net::{Answer, Error, Method, Request, Response};
use aratu_net::{Hear, Sent};

use crate::clock;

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
pub(crate) fn send(request: Request, hear: Hear) -> Sent {
    let answer = match STAND.with_borrow(Clone::clone) {
        Some(answer) => answer(&request),
        None if clock::is_told() => Err(Error::Unreachable),
        None => return aratu_shell::http()(request, hear),
    };
    hear(answer);
    Sent::done()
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
        heard: Arc<Mutex<Heard>>,
        _sent: Sent,
    },
}

/// The answer once it came, and who waits for it.
#[derive(Default)]
struct Heard {
    answer: Option<Answer>,
    waker: Option<Waker>,
}

fn lock<T>(mutex: &Mutex<T>) -> MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Future for Fetch {
    type Output = Answer;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Answer> {
        if let State::Asked(request) = &mut self.0 {
            let request = request.take().expect("it is sent once");
            let heard = Arc::new(Mutex::new(Heard::default()));
            let told = Arc::clone(&heard);
            let sent = send(
                request,
                Box::new(move |answer| {
                    let mut heard = lock(&told);
                    heard.answer = Some(answer);
                    let waker = heard.waker.take();
                    drop(heard);
                    if let Some(waker) = waker {
                        waker.wake();
                    }
                }),
            );
            self.0 = State::Sent { heard, _sent: sent };
        }
        let State::Sent { heard, .. } = &self.0 else {
            return Poll::Pending;
        };
        let mut heard = lock(heard);
        match heard.answer.take() {
            Some(answer) => Poll::Ready(answer),
            None => {
                heard.waker = Some(cx.waker().clone());
                Poll::Pending
            }
        }
    }
}
