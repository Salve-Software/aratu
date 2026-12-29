//! HTTP requests, WebSockets, and the interface a platform implements for them.

mod body;
#[cfg(feature = "conformance")]
pub mod conformance;
mod form;
mod receive;
mod request;
mod response;
pub mod websocket;

pub use body::Content;
#[doc(hidden)]
pub use body::{Body, BodyPart};
pub use form::{Pair, encoded};
pub use receive::{Callback, Receive, collect, save};
pub use request::{Method, Request};
pub use response::{Headers, Response};
use serde::{Deserialize, Serialize};

/// Why no response arrived. An HTTP error status is a response, and an error where `Response::ok` is
/// asked for.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize, thiserror::Error)]
pub enum Error {
    #[error("invalid URL: {0:?}")]
    InvalidUrl(String),
    #[error("the server is unreachable")]
    Unreachable,
    #[error("the request timed out")]
    TimedOut,
    #[error("the connection is not secure")]
    Untrusted,
    #[error("the server answered with error {0}")]
    Status(u16),
    #[error("not the expected JSON: {0}")]
    Json(String),
    #[error("the request failed: {0}")]
    Other(String),
    #[error("this platform cannot send requests")]
    Unsupported,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Sends an HTTP request without blocking.
pub type Sender = fn(Request, Box<dyn Receive>) -> RequestHandle;

/// A request in progress; dropping it cancels the request.
#[must_use = "dropping it cancels the request"]
#[derive(Default)]
pub struct RequestHandle {
    resume: Option<Box<dyn Fn() + Send>>,
    cancel: Option<Box<dyn FnOnce() + Send>>,
}

impl RequestHandle {
    pub fn new(resume: impl Fn() + Send + 'static, cancel: impl FnOnce() + Send + 'static) -> Self {
        Self {
            resume: Some(Box::new(resume)),
            cancel: Some(Box::new(cancel)),
        }
    }

    /// Creates one that is already finished.
    pub fn done() -> Self {
        Self::default()
    }

    /// Reads on after the receiver was full.
    pub fn resume(&self) {
        if let Some(resume) = &self.resume {
            resume();
        }
    }
}

impl Drop for RequestHandle {
    fn drop(&mut self) {
        if let Some(cancel) = self.cancel.take() {
            cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_request_is_cancelled_once() {
        let (sender, events) = std::sync::mpsc::channel();
        let resumed = sender.clone();
        let handle = RequestHandle::new(
            move || resumed.send("resumed").expect("a receiver"),
            move || sender.send("cancelled").expect("a receiver"),
        );
        assert!(events.try_recv().is_err());
        handle.resume();
        handle.resume();
        drop(handle);
        assert!(events.try_iter().eq(["resumed", "resumed", "cancelled"]));
        RequestHandle::done().resume();
    }
}
