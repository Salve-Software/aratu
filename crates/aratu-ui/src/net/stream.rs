use aratu_net::{Headers, Receive, Request, RequestHandle, Response, Result};

use super::mailbox::Mailbox;
use super::send;
use super::upload::Upload;

const LARGEST_UNREAD: usize = 1 << 20;

#[derive(Default)]
struct Arrived {
    head: Option<Response>,
    body: Vec<u8>,
    end: Option<Result<()>>,
}

impl Arrived {
    fn room(&self) -> usize {
        LARGEST_UNREAD.saturating_sub(self.body.len())
    }
}

struct Receiver(Mailbox<Arrived>);

impl Receive for Receiver {
    fn head(&mut self, response: Response) {
        self.0.update(|arrived| arrived.head = Some(response));
    }

    fn data(&mut self, bytes: &[u8]) {
        self.0
            .update(|arrived| arrived.body.extend_from_slice(bytes));
    }

    fn room(&self) -> usize {
        self.0.read(Arrived::room)
    }

    fn end(self: Box<Self>, result: Result<()>) {
        self.0.update(|arrived| arrived.end = Some(result));
    }
}

/// A response whose body is read as it arrives. Dropping it cancels the request.
pub struct ResponseStream {
    pub status: u16,
    /// The address that it comes from: the last one, if there were redirects.
    pub url: String,
    pub headers: Headers,
    arrived: Mailbox<Arrived>,
    unread: Vec<u8>,
    handle: RequestHandle,
}

impl std::fmt::Debug for ResponseStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut fields = f.debug_struct("ResponseStream");
        fields.field("status", &self.status).finish_non_exhaustive()
    }
}

impl ResponseStream {
    pub(super) async fn open(request: Request, upload: &Upload) -> Result<Self> {
        Self::open_with(|receiver| send(request, upload.around(receiver))).await
    }

    async fn open_with(send: impl FnOnce(Box<dyn Receive>) -> RequestHandle) -> Result<Self> {
        let arrived = Mailbox::new(Arrived::default());
        let handle = send(Box::new(Receiver(arrived.clone())));
        let head = arrived.wait_for(|arrived| {
            if let Some(head) = arrived.head.take() {
                return Some(Ok(head));
            }
            let end = arrived.end.clone()?;
            Some(end.map(|()| Response::default()))
        });
        let head = head.await?;
        Ok(Self {
            status: head.status,
            url: head.url,
            headers: head.headers,
            arrived,
            unread: Vec::new(),
            handle,
        })
    }

    /// Returns whether the status is in the 200 range.
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Returns the bytes that arrived since the last call, waiting for some, or `None` at the end of
    /// the body. The request pauses while 1 MB of them is unread.
    pub async fn chunk(&mut self) -> Result<Option<Vec<u8>>> {
        if !self.unread.is_empty() {
            return Ok(Some(std::mem::take(&mut self.unread)));
        }
        let mut was_full = false;
        let next = self.arrived.wait_for(|arrived| {
            if !arrived.body.is_empty() {
                was_full = arrived.room() == 0;
                return Some(Ok(Some(std::mem::take(&mut arrived.body))));
            }
            let end = arrived.end.clone()?;
            Some(end.map(|()| None))
        });
        let chunk = next.await;
        if was_full {
            self.handle.resume();
        }
        chunk
    }

    /// Returns the next line of the body without its line break, or `None` at the end.
    pub async fn line(&mut self) -> Result<Option<String>> {
        let mut searched = 0;
        loop {
            let unread = &self.unread[searched..];
            if let Some(end) = unread.iter().position(|byte| *byte == b'\n') {
                let mut line: Vec<u8> = self.unread.drain(..=searched + end).collect();
                line.pop();
                line.pop_if(|last| *last == b'\r');
                return Ok(Some(String::from_utf8_lossy(&line).into_owned()));
            }
            searched = self.unread.len();
            let mut before = std::mem::take(&mut self.unread);
            let Some(chunk) = self.chunk().await? else {
                let last = String::from_utf8_lossy(&before).into_owned();
                return Ok((!before.is_empty()).then_some(last));
            };
            before.extend(chunk);
            self.unread = before;
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::pin::pin;
    use std::rc::Rc;
    use std::sync::mpsc::{Receiver as Events, channel};
    use std::task::{Context, Poll, Waker};

    use super::*;

    fn now<T>(future: impl Future<Output = T>) -> T {
        let mut context = Context::from_waker(Waker::noop());
        match pin!(future).poll(&mut context) {
            Poll::Ready(value) => value,
            Poll::Pending => panic!("nothing arrived"),
        }
    }

    fn open() -> (ResponseStream, Box<dyn Receive>, Events<()>) {
        let (resumed, events) = channel();
        let receiver = Rc::new(RefCell::new(None));
        let kept = Rc::clone(&receiver);
        let stream = now(ResponseStream::open_with(|mut receiver| {
            receiver.head(Response::default());
            kept.replace(Some(receiver));
            RequestHandle::new(move || resumed.send(()).expect("a test"), || ())
        }));
        let receiver = receiver.take().expect("a receiver");
        (stream.expect("a response"), receiver, events)
    }

    #[test]
    fn a_stream_is_full_with_a_megabyte_unread_and_resumes_once_read() {
        let (mut stream, mut receiver, resumed) = open();
        receiver.data(&vec![7; LARGEST_UNREAD - 1]);
        assert_eq!(receiver.room(), 1);
        receiver.data(&[7]);
        assert_eq!(receiver.room(), 0);
        assert!(resumed.try_recv().is_err());
        let chunk = now(stream.chunk()).expect("a body").expect("a chunk");
        assert_eq!(chunk.len(), LARGEST_UNREAD);
        assert_eq!(receiver.room(), LARGEST_UNREAD);
        assert_eq!(resumed.try_iter().count(), 1);
    }

    #[test]
    fn a_stream_that_was_not_full_is_not_resumed() {
        let (mut stream, mut receiver, resumed) = open();
        receiver.data(b"low ");
        receiver.data(b"six");
        let chunk = now(stream.chunk()).expect("a body");
        assert_eq!(chunk.as_deref(), Some(&b"low six"[..]));
        receiver.end(Ok(()));
        assert_eq!(now(stream.chunk()), Ok(None));
        assert_eq!(resumed.try_iter().count(), 0);
    }
}
