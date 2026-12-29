//! What comes to an app from other threads and from outside, and how that is written on a tape.

use aratu_net::websocket::Message;
use aratu_net::{Error, Response, Result};

use super::bytes::{Reader, Writer};
use super::private;

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Arrival {
    Made(u64),
    Told(u64, Vec<u8>),
    Served(u64, Served),
    Image(u64),
}

impl Arrival {
    pub(crate) fn door(&self) -> Option<u64> {
        match self {
            Self::Made(door) | Self::Told(door, _) | Self::Served(door, _) => Some(*door),
            Self::Image(_) => None,
        }
    }
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Served {
    Sent(u64, u64),
    Head(Response),
    Data(Vec<u8>),
    Open,
    Message(Message),
    End(Result<()>),
}

impl Writer {
    fn head(&mut self, response: &Response) {
        self.number(response.status.into());
        self.text(&private::address(&response.url));
        self.number(response.headers.len() as u64);
        for (name, value) in &response.headers {
            self.text(name);
            self.text(&private::header(name, value));
        }
    }

    fn error(&mut self, error: &Error) {
        let (kind, told) = match error {
            Error::InvalidUrl(url) => (1, url.as_str()),
            Error::Unreachable => (2, ""),
            Error::TimedOut => (3, ""),
            Error::Untrusted => (4, ""),
            Error::Json(told) => (5, told.as_str()),
            Error::Unsupported => (6, ""),
            Error::Status(status) => {
                self.byte(7);
                return self.number((*status).into());
            }
            Error::Other(told) => (8, told.as_str()),
        };
        self.byte(kind);
        self.text(told);
    }

    fn served(&mut self, served: &Served) {
        match served {
            Served::Sent(sent, whole) => {
                self.byte(0);
                self.number(*sent);
                self.number(*whole);
            }
            Served::Head(response) => {
                self.byte(1);
                self.head(response);
            }
            Served::Data(bytes) => {
                self.byte(2);
                self.part(&private::answer(bytes));
            }
            Served::Open => self.byte(3),
            Served::Message(Message::Text(text)) => {
                self.byte(4);
                self.text(&private::message(text));
            }
            Served::Message(Message::Binary(bytes)) => {
                self.byte(5);
                self.part(bytes);
            }
            Served::End(Ok(())) => {
                self.byte(6);
                self.byte(0);
            }
            Served::End(Err(error)) => {
                self.byte(6);
                self.error(error);
            }
        }
    }

    pub(super) fn arrival(&mut self, arrival: &Arrival) {
        match arrival {
            Arrival::Made(door) => {
                self.byte(0);
                self.number(*door);
            }
            Arrival::Told(door, told) => {
                self.byte(1);
                self.number(*door);
                self.part(told);
            }
            Arrival::Served(door, served) => {
                self.byte(2);
                self.number(*door);
                self.served(served);
            }
            Arrival::Image(number) => {
                self.byte(3);
                self.number(*number);
            }
        }
    }
}

impl Reader<'_> {
    fn head(&mut self) -> Option<Response> {
        let status = u16::try_from(self.number()?).ok()?;
        let (url, count) = (self.text()?, self.size()?);
        let headers = (0..count).map(|_| Some((self.text()?, self.text()?)));
        Some(Response {
            status,
            url,
            headers: headers.collect::<Option<_>>()?,
            body: Vec::new(),
        })
    }

    fn end(&mut self) -> Option<Result<()>> {
        let kind = self.byte()?;
        Some(Err(match kind {
            0 => return Some(Ok(())),
            1 => Error::InvalidUrl(self.text()?),
            2..=4 | 6 => {
                self.text()?;
                match kind {
                    2 => Error::Unreachable,
                    3 => Error::TimedOut,
                    4 => Error::Untrusted,
                    _ => Error::Unsupported,
                }
            }
            5 => Error::Json(self.text()?),
            7 => Error::Status(u16::try_from(self.number()?).ok()?),
            8 => Error::Other(self.text()?),
            _ => return None,
        }))
    }

    fn served(&mut self) -> Option<Served> {
        Some(match self.byte()? {
            0 => Served::Sent(self.number()?, self.number()?),
            1 => Served::Head(self.head()?),
            2 => Served::Data(self.part()?.to_vec()),
            3 => Served::Open,
            4 => Served::Message(Message::Text(self.text()?)),
            5 => Served::Message(Message::Binary(self.part()?.to_vec())),
            6 => Served::End(self.end()?),
            _ => return None,
        })
    }

    pub(super) fn arrival(&mut self) -> Option<Arrival> {
        let (kind, number) = (self.byte()?, self.number()?);
        Some(match kind {
            0 => Arrival::Made(number),
            1 => Arrival::Told(number, self.part()?.to_vec()),
            2 => Arrival::Served(number, self.served()?),
            3 => Arrival::Image(number),
            _ => return None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_arrival_is_read_as_it_was_written() {
        let response = Response {
            status: 200,
            url: "https://a.b/c".into(),
            headers: vec![("content-type".into(), "text/plain".into())],
            body: Vec::new(),
        };
        let errors = [
            Error::InvalidUrl("a b".into()),
            Error::Unreachable,
            Error::TimedOut,
            Error::Untrusted,
            Error::Status(404),
            Error::Json("no `id`".into()),
            Error::Other("gone".into()),
            Error::Unsupported,
        ];
        let mut served = vec![
            Served::Sent(5, 10),
            Served::Head(response),
            Served::Data(vec![1, 2, 3]),
            Served::Open,
            Served::Message("maré".into()),
            Served::Message(Message::Binary(vec![9])),
            Served::End(Ok(())),
        ];
        served.extend(errors.map(|error| Served::End(Err(error))));
        let mut all = vec![
            Arrival::Made(200),
            Arrival::Told(2, b"[1]".to_vec()),
            Arrival::Image(3),
        ];
        all.extend(served.into_iter().map(|served| Arrival::Served(4, served)));
        let mut writer = Writer::default();
        for arrival in &all {
            writer.arrival(arrival);
        }
        let mut reader = Reader::new(&writer.bytes);
        for arrival in all {
            assert_eq!(reader.arrival(), Some(arrival));
        }
        aratu_damage::read_damaged(&writer.bytes, |copy| {
            let mut reader = Reader::new(copy);
            while reader.arrival().is_some() {}
        });
    }
}
