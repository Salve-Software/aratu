use aratu_net::{Headers, Receive, Request, RequestHandle, Response, Result};

use super::mailbox::Mailbox;
use super::send;

#[derive(Default)]
struct Arrived {
    head: Option<Response>,
    body: Vec<u8>,
    end: Option<Result<()>>,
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
    _handle: RequestHandle,
}

impl std::fmt::Debug for ResponseStream {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let mut fields = f.debug_struct("ResponseStream");
        fields.field("status", &self.status).finish_non_exhaustive()
    }
}

impl ResponseStream {
    pub(super) async fn open(request: Request) -> Result<Self> {
        let arrived = Mailbox::new(Arrived::default());
        let handle = send(request, Box::new(Receiver(arrived.clone())));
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
            _handle: handle,
        })
    }

    /// Returns whether the status is in the 200 range.
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Returns the bytes that arrived since the last call, waiting for some, or `None` at the end of
    /// the body.
    pub async fn chunk(&mut self) -> Result<Option<Vec<u8>>> {
        if !self.unread.is_empty() {
            return Ok(Some(std::mem::take(&mut self.unread)));
        }
        let next = self.arrived.wait_for(|arrived| {
            if !arrived.body.is_empty() {
                return Some(Ok(Some(std::mem::take(&mut arrived.body))));
            }
            let end = arrived.end.clone()?;
            Some(end.map(|()| None))
        });
        next.await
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
