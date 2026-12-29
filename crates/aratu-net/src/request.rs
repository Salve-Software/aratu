use std::borrow::Cow;
use std::mem;
use std::sync::Arc;
use std::time::Duration;

use serde::{Deserialize, Serialize};

use crate::body::{Body, Content};
use crate::form::{self, Pair};
use crate::response::find_header;
use crate::{Error, Result};

const DEFAULT_TIMEOUT: Duration = Duration::from_mins(1);

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum Method {
    #[default]
    Get,
    Head,
    Post,
    Put,
    Patch,
    Delete,
    Options,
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
            Self::Options => "OPTIONS",
        }
    }
}

/// An HTTP request. Cookies are neither stored nor sent unless set as a header.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    /// What is sent, but for files, which go in as they are sent. The server of a test gets all of it.
    pub body: Vec<u8>,
    pub timeout: Duration,
    contents: Vec<(usize, Content)>,
}

impl Request {
    pub fn new(method: Method, url: impl Into<String>) -> Self {
        Self {
            method,
            url: url.into(),
            headers: Vec::new(),
            body: Vec::new(),
            timeout: DEFAULT_TIMEOUT,
            contents: Vec::new(),
        }
    }

    pub fn get(url: impl Into<String>) -> Self {
        Self::new(Method::Get, url)
    }

    /// A request that sends a text, bytes or, by its path, a file.
    pub fn post(url: impl Into<String>, body: impl Into<Content>) -> Self {
        Self::new(Method::Post, url).body(body)
    }

    pub fn header(mut self, name: impl Into<String>, value: impl Into<String>) -> Self {
        self.headers.push((name.into(), value.into()));
        self
    }

    /// Sends a text, bytes or, by its path, a file, in place of what there was to send.
    pub fn body(mut self, body: impl Into<Content>) -> Self {
        self.contents.clear();
        self.body = match body.into() {
            Content::Bytes(bytes) => Arc::unwrap_or_clone(bytes),
            file @ Content::File(_) => {
                self.contents.push((0, file));
                Vec::new()
            }
        };
        self
    }

    #[doc(hidden)]
    pub fn has_files(&self) -> bool {
        !self.contents.is_empty()
    }

    /// Takes what is to be sent, for the platform that sends it.
    #[doc(hidden)]
    pub fn take_body(&mut self) -> Result<Body> {
        Body::new(mem::take(&mut self.body), mem::take(&mut self.contents))
    }

    /// Reads its files into `body`, as a server gets them.
    #[doc(hidden)]
    pub fn with_whole_body(mut self) -> Result<Self> {
        if !self.contents.is_empty() {
            self.body = self.take_body()?.read_whole()?;
        }
        Ok(self)
    }

    /// Has the copies made from now on share the bytes that they send.
    #[doc(hidden)]
    pub fn share_body(&mut self) {
        if self.contents.is_empty() && !self.body.is_empty() {
            let bytes = Arc::new(mem::take(&mut self.body));
            self.contents.push((0, Content::Bytes(bytes)));
        }
    }

    /// Returns the headers to send. As in browsers, a range is requested without compression.
    pub fn sent_headers(&self) -> impl Iterator<Item = (&str, &str)> {
        let has = |name| find_header(&self.headers, name).is_some();
        let is_plain_range = has("Range") && !has("Accept-Encoding");
        let own = self.headers.iter();
        let own = own.map(|(name, value)| (name.as_str(), value.as_str()));
        own.chain(is_plain_range.then_some(("Accept-Encoding", "identity")))
    }

    /// Sends a value as JSON, with its `Content-Type`.
    pub fn json(self, value: &impl Serialize) -> Result<Self> {
        let body = serde_json::to_vec(value).map_err(|error| Error::Json(error.to_string()))?;
        Ok(self.header("Content-Type", "application/json").body(body))
    }

    /// Adds parameters to the address: `query([("q", typed)])` asks for what was typed, whatever is in
    /// it.
    pub fn query<P: Pair>(mut self, parameters: impl IntoIterator<Item = P>) -> Self {
        form::add_to_address(&mut self.url, &form::joined(parameters));
        self
    }

    /// Sends names and values as a form of the web without files does, with its `Content-Type`.
    pub fn form<P: Pair>(self, fields: impl IntoIterator<Item = P>) -> Self {
        self.header("Content-Type", "application/x-www-form-urlencoded")
            .body(form::joined(fields))
    }

    /// Adds a text to a form with files, `multipart/form-data`.
    pub fn part(mut self, name: &str, text: impl AsRef<str>) -> Self {
        let place = self.add_part(name, None);
        self.body.splice(place..place, text.as_ref().bytes());
        self
    }

    /// Adds a file to a form, by its path as `pick_photos` gives it or as bytes: `file("photo",
    /// "boat.jpg", path)`. It is read as it is sent, and `file_name` says what kind it is.
    pub fn file(mut self, name: &str, file_name: &str, content: impl Into<Content>) -> Self {
        let place = self.add_part(name, Some(file_name));
        self.contents.push((place, content.into()));
        self
    }

    fn add_part(&mut self, name: &str, file_name: Option<&str>) -> usize {
        let has_parts = find_header(&self.headers, "Content-Type")
            .is_some_and(|kind| form::boundary_in(kind).is_some());
        if !has_parts {
            let kind = ("Content-Type".to_owned(), form::new_kind());
            self.headers.push(kind);
            self.body.clear();
            self.contents.clear();
        }
        let kind = find_header(&self.headers, "Content-Type").unwrap_or_default();
        let boundary = form::boundary_in(kind).unwrap_or_default();
        form::add_part(&mut self.body, boundary, name, file_name)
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

impl From<&String> for Request {
    fn from(url: &String) -> Self {
        Self::get(url)
    }
}

impl From<Cow<'_, str>> for Request {
    fn from(url: Cow<'_, str>) -> Self {
        Self::get(url)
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
        let address = String::from("https://tide.example");
        assert_eq!(Request::from(&address), same);
        assert_eq!(Request::from(Cow::from(address)), same);
        assert_eq!(same.timeout, DEFAULT_TIMEOUT);
    }

    #[test]
    fn only_a_range_that_does_not_say_its_encoding_refuses_compression() {
        let request = Request::get("https://tide.example").header("X-Note", "low");
        assert!(request.sent_headers().eq([("X-Note", "low")]));
        let range = request.header("range", "bytes=0-3");
        let encoding = range.sent_headers().last();
        assert_eq!(encoding, Some(("Accept-Encoding", "identity")));
        let own = range.header("accept-encoding", "gzip");
        assert_eq!(own.sent_headers().last(), Some(("accept-encoding", "gzip")));
        assert_eq!(own.sent_headers().count(), 3);
    }

    #[test]
    fn a_value_is_sent_as_json() {
        let request = Request::new(Method::Put, "https://tide.example/notes/7");
        let request = request.json(&("low", 6)).expect("a value JSON can hold");
        assert_eq!(request.body, br#"["low",6]"#);
        let kind = ("Content-Type".to_owned(), "application/json".to_owned());
        assert_eq!(request.headers, [kind]);
    }

    #[test]
    fn a_value_json_cannot_hold_is_an_error() {
        let nameless = std::collections::BTreeMap::from([((1, 2), 3)]);
        let request = Request::get("https://tide.example").json(&nameless);
        assert!(matches!(request, Err(Error::Json(_))));
    }
}
