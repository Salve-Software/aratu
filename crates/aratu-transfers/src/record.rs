//! What is kept of a transfer on the disk: what was asked, how far it is and how it ended.

use std::time::Duration;

use aratu_ui::net::{Error, Method, Request, Response};
use serde::{Deserialize, Serialize};

use crate::Bytes;
use crate::place::Place;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub(crate) struct Id(pub(crate) u64);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Terms {
    pub(crate) has_title: bool,
    pub(crate) is_unmetered: bool,
}

// One of the times that a transfer was started. What is told of an earlier one comes too late.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Start {
    pub(crate) id: Id,
    pub(crate) time: u32,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum Kind {
    Download(Place),
    Upload,
}

#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Asked {
    pub(crate) method: Method,
    pub(crate) url: String,
    pub(crate) headers: Vec<(String, String)>,
    pub(crate) body: Option<Place>,
    pub(crate) timeout: Duration,
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) enum End {
    Answered(Response),
    Failed(Error),
}

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub(crate) struct Record {
    pub(crate) name: String,
    pub(crate) kind: Kind,
    pub(crate) number: u32,
    pub(crate) times_started: u32,
    #[serde(rename = "secret_request", with = "as_text")]
    pub(crate) asked: Asked,
    pub(crate) title: Option<String>,
    pub(crate) is_unmetered: bool,
    pub(crate) is_wanted: bool,
    pub(crate) is_leaving: bool,
    pub(crate) end: Option<End>,
    pub(crate) version: Option<String>,
    pub(crate) bytes: Bytes,
}

impl Id {
    pub(crate) fn of(name: &str) -> Self {
        const FNV_OFFSET: u64 = 0xcbf2_9ce4_8422_2325;
        const FNV_PRIME: u64 = 0x0100_0000_01b3;
        let step = |hash: u64, byte| (hash ^ u64::from(byte)).wrapping_mul(FNV_PRIME);
        Self(name.bytes().fold(FNV_OFFSET, step))
    }
}

impl Asked {
    pub(crate) fn of(request: &Request, body: Option<Place>) -> Self {
        Self {
            method: request.method,
            url: request.url.clone(),
            headers: request.headers.clone(),
            body,
            timeout: request.timeout,
        }
    }

    pub(crate) fn request(&self) -> Request {
        let mut request = Request::new(self.method, &self.url);
        request.headers.clone_from(&self.headers);
        request.timeout = self.timeout;
        match &self.body {
            Some(file) => request.body(file.path()),
            None => request,
        }
    }

    pub(crate) fn is_of_the_same_place(&self, other: &Self) -> bool {
        let place = |asked: &Self| asked.url.find(['?', '#']).unwrap_or(asked.url.len());
        self.url[..place(self)] == other.url[..place(other)]
    }
}

impl Record {
    pub(crate) fn new(name: String, kind: Kind, asked: Asked) -> Self {
        Self {
            name,
            kind,
            number: 0,
            times_started: 0,
            asked,
            title: None,
            is_unmetered: false,
            is_wanted: false,
            is_leaving: false,
            end: None,
            version: None,
            bytes: Bytes::default(),
        }
    }

    pub(crate) fn id(&self) -> Id {
        Id::of(&self.name)
    }

    pub(crate) fn start(&self) -> Start {
        Start {
            id: self.id(),
            time: self.times_started,
        }
    }

    pub(crate) fn terms(&self) -> Terms {
        Terms {
            has_title: self.title.is_some(),
            is_unmetered: self.is_unmetered,
        }
    }

    pub(crate) fn is_under_way(&self) -> bool {
        self.is_wanted && self.end.is_none()
    }

    pub(crate) fn all_of_it(&self) -> Bytes {
        let done = match &self.kind {
            Kind::Download(place) => place.length().unwrap_or_default(),
            Kind::Upload => self.bytes.whole.unwrap_or_default(),
        };
        let whole = Some(done);
        Bytes { done, whole }
    }

    pub(crate) fn is_done(&self) -> bool {
        matches!(&self.end, Some(End::Answered(answer)) if answer.is_ok())
    }
}

// Who somebody is may be in the address and in the headers. A session has nothing of what is a text with such
// a name.
mod as_text {
    use serde::de::DeserializeOwned;
    use serde::ser::Error;
    use serde::{Deserialize, Deserializer, Serialize, Serializer};

    pub(super) fn serialize<T: Serialize, S: Serializer>(
        value: &T,
        out: S,
    ) -> Result<S::Ok, S::Error> {
        let text = serde_json::to_string(value).map_err(S::Error::custom)?;
        out.serialize_str(&text)
    }

    pub(super) fn deserialize<'de, T: DeserializeOwned + Default, D: Deserializer<'de>>(
        from: D,
    ) -> Result<T, D::Error> {
        let text = String::deserialize(from)?;
        Ok(serde_json::from_slice(text.as_bytes()).unwrap_or_default())
    }
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use super::*;

    #[test]
    fn a_name_has_one_number() {
        assert_eq!(Id::of("a"), Id(0xaf63_dc4c_8601_ec8c));
        assert_ne!(Id::of("data/harbor.mp4"), Id::of("data/harbour.mp4"));
    }

    fn asked(url: &str) -> Asked {
        Asked::of(&Request::get(url), None)
    }

    #[test]
    fn a_request_is_the_same_once_it_was_kept() {
        let film = PathBuf::from("/films/harbor.mp4");
        let request = Request::new(Method::Put, "https://tide.example/film")
            .header("Authorization", "Bearer 7")
            .timeout(Duration::from_secs(9))
            .body(&film);
        let asked = Asked::of(&request, Some(Place::Elsewhere(film)));
        let record = Record::new("film".into(), Kind::Upload, asked);
        let json = serde_json::to_string(&record).expect("JSON");
        assert!(json.contains(r#""secret_request":"{\"method\""#), "{json}");
        let read: Record = serde_json::from_str(&json).expect("what was written");
        assert_eq!(read, record);
        assert_eq!(read.asked.request(), request);
    }

    #[test]
    fn an_address_that_is_signed_anew_is_of_the_same_place() {
        let film = asked("https://tide.example/film?signature=7");
        assert!(film.is_of_the_same_place(&asked("https://tide.example/film?signature=8")));
        assert!(film.is_of_the_same_place(&asked("https://tide.example/film")));
        assert!(!film.is_of_the_same_place(&asked("https://tide.example/films?signature=7")));
    }
}
