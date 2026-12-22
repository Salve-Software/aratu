//! HTTP requests and responses, and the interface a platform implements to send them.

#[cfg(feature = "conformance")]
pub mod conformance;

use std::string::FromUtf8Error;
use std::time::Duration;

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(60);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Method {
    #[default]
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    pub const fn name(self) -> &'static str {
        match self {
            Self::Get => "GET",
            Self::Head => "HEAD",
            Self::Post => "POST",
            Self::Put => "PUT",
            Self::Patch => "PATCH",
            Self::Delete => "DELETE",
        }
    }
}

/// An HTTP request. Cookies are neither stored nor sent unless set as a header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub timeout: Duration,
}

impl Request {
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: Vec::new(),
            timeout: DEFAULT_TIMEOUT,
        }
    }

    pub fn get(url: impl Into<String>) -> Self {
        Self::new(Method::Get, url)
    }

    pub fn post(url: impl Into<String>, body: impl Into<Vec<u8>>) -> Self {
        Self::new(Method::Post, url).body(body)
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    pub fn body(mut self, body: impl Into<Vec<u8>>) -> Self {
        self.body = body.into();
        self
    }

    /// Fails the request when no data arrives for this long.
    pub fn timeout(mut self, timeout: Duration) -> Self {
        self.timeout = timeout;
        self
    }
}

impl From<&str> for Request {
    fn from(url: &str) -> Self {
        Self::get(url)
    }
}

impl From<String> for Request {
    fn from(url: String) -> Self {
        Self::get(url)
    }
}

/// An HTTP response, after redirects, with the body decompressed.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
}

impl Response {
    /// Returns whether the status is in the 200 range.
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Returns the value of a header; the name is case-insensitive.
    pub fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        let (_, value) = headers.find(|(own, _)| own.eq_ignore_ascii_case(name))?;
        Some(value)
    }

    /// Decodes the body as UTF-8.
    pub fn text(self) -> Result<String, FromUtf8Error> {
        String::from_utf8(self.body)
    }
}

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
    #[error("the request failed: {0}")]
    Other(String),
    #[error("this platform cannot send requests")]
    Unsupported,
}

pub type Result<T, E = Error> = std::result::Result<T, E>;

/// Receives the result, on any thread.
pub type Callback = Box<dyn FnOnce(Result<Response>) + Send>;

/// Sends a request without blocking.
pub type Sender = fn(Request, Callback) -> RequestHandle;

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
    fn a_request_is_built_one_part_at_a_time() {
        let request = Request::post("https://tide.example/notes", "low at six")
            .header("Content-Type", "text/plain")
            .timeout(Duration::from_secs(5));
        assert_eq!(
            (request.method.name(), &*request.body),
            ("POST", &b"low at six"[..])
        );
        assert_eq!(request.headers.len(), 1);
        let same = Request::get("https://tide.example");
        assert_eq!(Request::from("https://tide.example"), same);
        assert_eq!(same.timeout, DEFAULT_TIMEOUT);
    }

    #[test]
    fn header_names_are_case_insensitive() {
        let response = Response {
            status: 204,
            headers: vec![("Content-Type".into(), "text/plain".into())],
            body: b"tide".to_vec(),
        };
        assert!(response.is_ok());
        assert_eq!(response.header("content-type"), Some("text/plain"));
        assert_eq!(response.header("etag"), None);
        assert_eq!(response.text().as_deref(), Ok("tide"));
        assert!(!Response::default().is_ok());
    }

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
