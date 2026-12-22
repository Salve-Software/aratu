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
    #[error("{0:?} is not an address to ask")]
    Address(String),
    #[error("nobody is there: the device is offline, or the server is")]
    Unreachable,
    #[error("no answer came in time")]
    TimedOut,
    #[error("the connection is not one to trust")]
    Untrusted,
    #[error("it went wrong on the way: {0}")]
    Broken(String),
    #[error("there is nothing to ask with on this system")]
    Unsupported,
}

pub type Answer = Result<Response, Error>;

/// Receives the result, on any thread.
pub type Callback = Box<dyn FnOnce(Answer) + Send>;

/// Sends a request without blocking.
pub type Sender = fn(Request, Callback) -> RequestHandle;

/// A request in progress; dropping it cancels the request.
#[must_use = "the request is given up when this is dropped"]
pub struct RequestHandle(Option<Box<dyn FnOnce() + Send>>);

impl RequestHandle {
    pub fn new(give_up: impl FnOnce() + Send + 'static) -> Self {
        Self(Some(Box::new(give_up)))
    }

    /// Creates one that is already finished.
    pub fn done() -> Self {
        Self(None)
    }
}

impl Drop for RequestHandle {
    fn drop(&mut self) {
        if let Some(give_up) = self.0.take() {
            give_up();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_request_is_written_a_piece_at_a_time() {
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
    fn a_header_is_found_by_its_name_in_any_case() {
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
    fn a_request_let_go_of_is_given_up_once() {
        let (told, given_up) = std::sync::mpsc::channel();
        let sent = RequestHandle::new(move || told.send(()).expect("it is heard"));
        assert!(given_up.try_recv().is_err());
        drop(sent);
        assert_eq!(given_up.try_iter().count(), 1);
        drop(RequestHandle::done());
    }
}
