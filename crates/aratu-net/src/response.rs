use std::string::FromUtf8Error;

use serde::de::DeserializeOwned;
use serde::{Deserialize, Serialize};

use crate::{Error, Result};

/// The name and the value of each header, in the order they arrived.
pub type Headers = Vec<(String, String)>;

pub(crate) fn find_header<'a>(headers: &'a Headers, name: &str) -> Option<&'a str> {
    let mut headers = headers.iter();
    let (_, value) = headers.find(|(own, _)| own.eq_ignore_ascii_case(name))?;
    Some(value)
}

/// An HTTP response, after redirects, with the body decompressed.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Response {
    pub status: u16,
    /// The address that it came from: the last one, if there were redirects.
    pub url: String,
    pub headers: Headers,
    pub body: Vec<u8>,
}

impl Response {
    /// Returns whether the status is in the 200 range.
    pub fn is_ok(&self) -> bool {
        (200..300).contains(&self.status)
    }

    /// Returns the response if its status is in the 200 range, and `Error::Status` if it is not, as in
    /// `fetch(address).await?.ok()?.json()`.
    pub fn ok(self) -> Result<Self> {
        if self.is_ok() {
            Ok(self)
        } else {
            Err(Error::Status(self.status))
        }
    }

    /// Returns the value of a header; the name is case-insensitive.
    pub fn header(&self, name: &str) -> Option<&str> {
        find_header(&self.headers, name)
    }

    /// Decodes the body as UTF-8.
    pub fn text(self) -> Result<String, FromUtf8Error> {
        String::from_utf8(self.body)
    }

    /// Reads the body as JSON.
    pub fn json<T: DeserializeOwned>(&self) -> Result<T> {
        serde_json::from_slice(&self.body).map_err(|error| Error::Json(error.to_string()))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn header_names_are_case_insensitive() {
        let response = Response {
            status: 204,
            headers: vec![("Content-Type".into(), "text/plain".into())],
            body: b"tide".to_vec(),
            ..Response::default()
        };
        assert!(response.is_ok());
        assert_eq!(response.header("content-type"), Some("text/plain"));
        assert_eq!(response.header("etag"), None);
        assert_eq!(response.text().as_deref(), Ok("tide"));
        assert!(!Response::default().is_ok());
    }

    #[test]
    fn a_response_with_an_error_status_is_an_error_where_it_is_asked() {
        let with = |status| Response {
            status,
            ..Response::default()
        };
        assert_eq!(with(204).ok(), Ok(with(204)));
        let error = with(404).ok().expect_err("nothing is there");
        assert_eq!(error, Error::Status(404));
        assert_eq!(error.to_string(), "the server answered with error 404");
    }

    #[test]
    fn a_body_is_read_as_json_or_says_where_it_is_wrong() {
        let of = |body: &str| Response {
            body: body.into(),
            ..Response::default()
        };
        assert_eq!(of(r#"["low", 6]"#).json(), Ok(("low".to_owned(), 6)));
        let wrong = of(r#"["low", six]"#).json::<(String, u8)>();
        let Err(Error::Json(reason)) = wrong else {
            panic!("{wrong:?}");
        };
        assert!(reason.contains("line 1 column 9"), "{reason}");
    }
}
