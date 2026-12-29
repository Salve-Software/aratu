//! HTTP requests and WebSockets.

mod mailbox;
pub(crate) mod network;
mod retry;
pub(crate) mod server;
mod stream;
mod upload;
mod websocket;

use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::task::{Context, Poll};

pub use aratu_net::websocket::Message;
#[doc(hidden)]
pub use aratu_net::{Body, BodyPart, Receive, RequestHandle};
use aratu_net::{Callback, collect, save};
pub use aratu_net::{Content, Error, Method, Request, Response, Result, encoded};
use aratu_reactive::Signal;
#[doc(hidden)]
pub use aratu_shell::http;
#[doc(hidden)]
pub use server::{ask_responder, has_responder, take_asked, take_asked_and_awaited};
pub use server::{delay_answers, reach_servers, respond_after, respond_once, respond_with};
pub use stream::ResponseStream;
pub use websocket::{WebSocket, accept_sockets_with};

use crate::{WorkGuard, reply, tape, work_guard};
use retry::{Retry, WaitForNetwork};
use server::Pace;
use upload::Upload;

struct Awaited {
    receiver: Box<dyn Receive>,
    guard: WorkGuard,
}

impl Receive for Awaited {
    fn sent(&mut self, sent: u64, whole: u64) {
        self.receiver.sent(sent, whole);
    }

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
    send_at(Pace::AtOnce, request, receiver)
}

/// Sends a request for a crate that shows how much of the answer is there, which the server of a test brings
/// bit by bit.
#[doc(hidden)]
pub fn transfer(request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    send_at(Pace::BitByBit, request, receiver)
}

fn send_at(pace: Pace, request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    let send = |request, receiver| send_to_server(request, receiver, pace);
    tape::server::ask(request, receiver, send)
}

fn send_to_server(request: Request, receiver: Box<dyn Receive>, pace: Pace) -> RequestHandle {
    if !server::is_asked() {
        let guard = work_guard();
        return aratu_shell::http()(request, Box::new(Awaited { receiver, guard }));
    }
    server::send(request, receiver, pace)
}

struct Asked {
    request: Request,
    retry: Option<Box<dyn Retry>>,
    upload: Upload,
}

impl Asked {
    async fn answer<T>(mut self, ask: impl AsyncFn(Request, &Upload) -> Result<T>) -> Result<T> {
        let upload = &self.upload;
        while let Some(retry) = &mut self.retry {
            self.request.share_body();
            let answer = upload.follow(ask(self.request.clone(), upload)).await;
            match &answer {
                Err(error) if retry.goes_again(error).await => {}
                _ => return answer,
            }
        }
        upload.follow(ask(self.request, upload)).await
    }
}

async fn whole(
    request: Request,
    upload: &Upload,
    receiver: impl FnOnce(Callback) -> Box<dyn Receive>,
) -> Result<Response> {
    let (sender, response) = reply();
    let callback = Box::new(move |result| sender.send(result));
    let _handle = send(request, upload.around(receiver(callback)));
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
            upload: Upload::default(),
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
        if let Some(Asked { request, retry, .. }) = &mut self.unsent {
            *retry = Some(Box::new(WaitForNetwork::new(request.method)));
        }
        self
    }

    /// Tells `sent` how much of a photo or another file was sent, from 0 to 1, as a `progress_bar` takes
    /// it. It is 1 some time before the server has answered.
    pub fn upload_progress(mut self, sent: Signal<f32>) -> Self {
        if let Some(asked) = &mut self.unsent {
            asked.upload = Upload::told_to(sent);
        }
        self
    }

    /// Writes the body of a successful response to a file, which appears once it is complete. The
    /// response comes without it.
    pub async fn save_to(self, file: impl Into<PathBuf>) -> Result<Response> {
        let file = file.into();
        let to_file = |callback| save(file.clone(), callback);
        let asked = self.into_asked()?;
        asked
            .answer(async |request, upload| whole(request, upload, to_file).await)
            .await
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
            let answer =
                asked.answer(async |request, upload| whole(request, upload, collect).await);
            self.response = Some(Box::pin(answer));
        }
        match &mut self.response {
            Some(response) => response.as_mut().poll(cx),
            None => Poll::Pending,
        }
    }
}
