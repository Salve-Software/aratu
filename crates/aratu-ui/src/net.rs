//! HTTP requests and WebSockets.

mod mailbox;
pub(crate) mod network;
mod retry;
pub(crate) mod server;
mod stream;
mod websocket;

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll};

pub use aratu_net::websocket::Message;
use aratu_net::{Callback, Receive, RequestHandle, collect, save};
pub use aratu_net::{Content, Error, Method, Request, Response, Result, encoded};
#[doc(hidden)]
pub use server::{ask_responder, has_responder, take_asked};
pub use server::{delay_answers, reach_servers, respond_after, respond_once, respond_with};
pub use stream::ResponseStream;
pub use websocket::{WebSocket, accept_sockets_with};

use crate::{WorkGuard, reply, work_guard};
use retry::{Retry, WaitForNetwork};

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
    if !server::is_asked() {
        let guard = work_guard();
        return aratu_shell::http()(request, Box::new(Awaited { receiver, guard }));
    }
    server::send(request, receiver)
}

struct Asked {
    request: Request,
    retry: Option<Box<dyn Retry>>,
}

impl Asked {
    async fn answer<T>(mut self, ask: impl AsyncFn(Request) -> Result<T>) -> Result<T> {
        while let Some(retry) = &mut self.retry {
            self.request.share_body();
            let answer = ask(self.request.clone()).await;
            match &answer {
                Err(error) if retry.goes_again(error).await => {}
                _ => return answer,
            }
        }
        ask(self.request).await
    }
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
        unsent: Some(Asked {
            request: request.into(),
            retry: None,
        }),
        response: None,
    }
}

/// The future of a `fetch` call.
#[must_use = "nothing is sent before it is awaited"]
pub struct Fetch {
    unsent: Option<Asked>,
    response: Option<Pin<Box<dyn Future<Output = Result<Response>>>>>,
}

impl Fetch {
    fn into_asked(self) -> Result<Asked> {
        let sent = || Error::Other("the request was sent already".into());
        self.unsent.ok_or_else(sent)
    }

    /// Waits while there is no network, instead of failing with `Error::Unreachable`, and sends the
    /// request once it is back. One that is a `POST` or a `PATCH` does not reach a server twice.
    pub fn wait_for_network(mut self) -> Self {
        if let Some(Asked { request, retry }) = &mut self.unsent {
            *retry = Some(Box::new(WaitForNetwork::new(request.method)));
        }
        self
    }

    /// Writes the body of a successful response to a file, which appears once it is complete. The
    /// response comes without it.
    pub async fn save_to(self, file: impl Into<PathBuf>) -> Result<Response> {
        let file = file.into();
        let to_file = |callback| save(file.clone(), callback);
        let asked = self.into_asked()?;
        asked.answer(|request| whole(request, to_file)).await
    }

    /// Returns the response as soon as it begins, to read its body as it arrives.
    pub async fn stream(self) -> Result<ResponseStream> {
        self.into_asked()?.answer(ResponseStream::open).await
    }
}

impl Future for Fetch {
    type Output = Result<Response>;

    fn poll(mut self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        if let Some(asked) = self.unsent.take() {
            let answer = asked.answer(|request| whole(request, collect));
            self.response = Some(Box::pin(answer));
        }
        match &mut self.response {
            Some(response) => response.as_mut().poll(cx),
            None => Poll::Pending,
        }
    }
}
