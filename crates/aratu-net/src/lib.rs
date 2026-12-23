//! HTTP requests, WebSockets, and the interface a platform implements for them.

#[cfg(feature = "conformance")]
pub mod conformance;
mod receive;
mod request;
mod response;
pub mod websocket;

pub use receive::{Callback, Receive, collect, save};
pub use request::{Method, Request};
pub use response::{Headers, Response};

/// Why no response arrived. An HTTP error status is a response, not an error.
#[derive(Clone, Debug, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    #[error("invalid URL: {0:?}")]
    InvalidUrl(String),
    #[error("the server is unreachable")]
    Unreachable,
    #[error("the request timed out")]
    TimedOut,
    #[error("the connection is not secure")]
    Untrusted,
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
pub struct RequestHandle(Option<Box<dyn FnOnce() + Send>>);

impl RequestHandle {
    pub fn new(cancel: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(cancel)))
    }

    /// Creates one that is already finished.
    pub fn done() -> Self {
        Self(None)
    }
}

impl Drop for RequestHandle {
    fn drop(&mut self) {
        if let Some(cancel) = self.0.take() {
            cancel();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dropped_request_is_cancelled_once() {
        let (sender, cancelled) = std::sync::mpsc::channel();
        let handle = RequestHandle::new(move || sender.send(()).expect("a receiver"));
        assert!(cancelled.try_recv().is_err());
        drop(handle);
        assert_eq!(cancelled.try_iter().count(), 1);
        drop(RequestHandle::done());
    }
}
