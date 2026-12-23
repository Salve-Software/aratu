use super::digest::{accept_key, random_key};
use crate::response::{Headers, find_header};
use crate::{Error, Request, Result};

const LARGEST_HEAD: usize = 64 << 10;

/// Where a WebSocket connects to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Address {
    pub is_secure: bool,
    pub host: String,
    pub port: u16,
    path: String,
}

impl Address {
    /// Reads a `ws` or `wss` URL.
    pub fn parse(url: &str) -> Result<Self> {
        Self::find(url).ok_or_else(|| Error::InvalidUrl(url.into()))
    }

    fn find(url: &str) -> Option<Self> {
        let (scheme, rest) = url.split_once("://")?;
        let is_secure = match scheme.to_ascii_lowercase().as_str() {
            "wss" => true,
            "ws" => false,
            _ => return None,
        };
        let rest = rest.split('#').next()?;
        let (authority, path) = rest.split_at(rest.find(['/', '?']).unwrap_or(rest.len()));
        let (host, port) = match authority.strip_prefix('[') {
            Some(inside) => {
                let (host, after) = inside.split_once(']')?;
                (
                    host,
                    if after.is_empty() {
                        None
                    } else {
                        Some(after.strip_prefix(':')?)
                    },
                )
            }
            None => match authority.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (authority, None),
            },
        };
        let is_plain = |text: &str| text.bytes().all(|byte| byte.is_ascii_graphic());
        if host.is_empty() || host.contains('@') || !is_plain(host) || !is_plain(path) {
            return None;
        }
        let port = match port {
            Some(port) => port.parse().ok()?,
            None if is_secure => 443,
            None => 80,
        };
        let path = if path.starts_with('/') {
            path.into()
        } else {
            format!("/{path}")
        };
        Some(Self {
            is_secure,
            host: host.into(),
            port,
            path,
        })
    }

    fn authority(&self) -> String {
        let host = if self.host.contains(':') {
            format!("[{}]", self.host)
        } else {
            self.host.clone()
        };
        let default = if self.is_secure { 443 } else { 80 };
        if self.port == default {
            host
        } else {
            format!("{host}:{}", self.port)
        }
    }
}

pub(super) struct Handshake {
    key: String,
    received: Vec<u8>,
}

impl Handshake {
    pub(super) fn new(address: &Address, request: &Request) -> Result<(Self, Vec<u8>)> {
        let key = random_key();
        let mut head = format!(
            "GET {} HTTP/1.1\r\nHost: {}\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Key: {key}\r\nSec-WebSocket-Version: 13\r\n",
            address.path,
            address.authority()
        );
        for (name, value) in &request.headers {
            if [name, value].iter().any(|text| text.contains(['\r', '\n'])) {
                return Err(Error::Other(format!("a line break in the header {name:?}")));
            }
            head.extend([name, ": ", value, "\r\n"]);
        }
        head.push_str("\r\n");
        let handshake = Self {
            key,
            received: Vec::new(),
        };
        Ok((handshake, head.into_bytes()))
    }

    pub(super) fn receive(&mut self, bytes: &[u8]) -> Result<Option<Vec<u8>>> {
        let seen = self.received.len().saturating_sub(3);
        self.received.extend_from_slice(bytes);
        let end = self.received[seen..]
            .windows(4)
            .position(|four| four == b"\r\n\r\n");
        let Some(end) = end.map(|end| seen + end) else {
            if self.received.len() > LARGEST_HEAD {
                return Err(Error::Other("the answer has no end".into()));
            }
            return Ok(None);
        };
        let after = self.received.split_off(end + 4);
        self.check(&String::from_utf8_lossy(&self.received))?;
        Ok(Some(after))
    }

    fn check(&self, head: &str) -> Result<()> {
        let mut lines = head.split("\r\n");
        let status = lines.next().unwrap_or("");
        let code = status.split(' ').nth(1).unwrap_or("");
        if !status.starts_with("HTTP/1.1 ") || code != "101" {
            return Err(Error::Other(format!("the server refused it: {status}")));
        }
        let headers: Headers = lines
            .filter_map(|line| line.split_once(':'))
            .map(|(name, value)| (name.trim().into(), value.trim().into()))
            .collect();
        let is = |name: &str, expected: &str| {
            let value = find_header(&headers, name).unwrap_or("");
            value
                .split(',')
                .any(|word| word.trim().eq_ignore_ascii_case(expected))
        };
        let accepted =
            find_header(&headers, "Sec-WebSocket-Accept") == Some(&accept_key(&self.key));
        if !is("Upgrade", "websocket") || !is("Connection", "Upgrade") || !accepted {
            return Err(Error::Other("the server does not speak WebSocket".into()));
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn address(url: &str) -> Option<(bool, String, u16, String)> {
        let found = Address::parse(url).ok()?;
        Some((found.is_secure, found.authority(), found.port, found.path))
    }

    #[test]
    fn an_address_has_a_host_a_port_and_a_path() {
        let of = |is_secure, authority: &str, port, path: &str| {
            Some((is_secure, authority.to_owned(), port, path.to_owned()))
        };
        assert_eq!(
            address("wss://tide.example"),
            of(true, "tide.example", 443, "/")
        );
        assert_eq!(
            address("ws://tide.example:8080/live?at=low#now"),
            of(false, "tide.example:8080", 8080, "/live?at=low")
        );
        assert_eq!(
            address("WS://tide.example?low"),
            of(false, "tide.example", 80, "/?low")
        );
        assert_eq!(address("ws://[::1]:9/"), of(false, "[::1]:9", 9, "/"));
        let wrong = [
            "",
            "tide.example",
            "https://tide.example",
            "wss://",
            "wss://:80",
            "ws://a:b",
            "ws://a:70000",
            "ws://me@tide.example",
            "ws://ti de",
            "ws://a/b c",
            "ws://[::1",
            "ws://a/\r\nX: y",
        ];
        for url in wrong {
            assert_eq!(address(url), None, "{url:?}");
        }
    }

    fn answer(key: &str) -> String {
        format!(
            "HTTP/1.1 101 Switching Protocols\r\nupgrade: WebSocket\r\n\
             Connection: keep-alive, Upgrade\r\nSec-WebSocket-Accept: {}\r\n\r\n",
            accept_key(key)
        )
    }

    fn handshake() -> (Handshake, String) {
        let address = Address::parse("ws://tide.example/live").expect("an address");
        let request = Request::get("").header("Authorization", "Bearer low");
        let (handshake, head) = Handshake::new(&address, &request).expect("a handshake");
        (handshake, String::from_utf8(head).expect("a text"))
    }

    #[test]
    fn the_answer_may_come_in_pieces_with_a_frame_behind_it() {
        let (mut handshake, head) = handshake();
        assert!(
            head.starts_with("GET /live HTTP/1.1\r\nHost: tide.example\r\n"),
            "{head}"
        );
        assert!(
            head.ends_with("\r\nAuthorization: Bearer low\r\n\r\n"),
            "{head}"
        );
        let answer = answer(&handshake.key);
        let (first, last) = answer.as_bytes().split_at(answer.len() - 1);
        for byte in first {
            assert_eq!(handshake.receive(&[*byte]), Ok(None));
        }
        let frame = b"\x81\x00";
        let after = handshake.receive(&[last, frame].concat());
        assert_eq!(after, Ok(Some(frame.to_vec())));
    }

    #[test]
    fn an_answer_that_is_no_websocket_is_refused() {
        let refusals = [
            "HTTP/1.1 403 Forbidden\r\n\r\n".to_owned(),
            "HTTP/1.1 101 Switching Protocols\r\n\r\n".to_owned(),
            answer("another key"),
            answer("k").replace("WebSocket", "h2c"),
        ];
        for refusal in refusals {
            let (mut handshake, _) = handshake();
            let result = handshake.receive(refusal.as_bytes());
            assert!(
                matches!(result, Err(Error::Other(_))),
                "{refusal}: {result:?}"
            );
        }
        let (mut endless, _) = handshake();
        assert!(endless.receive(&vec![b'a'; LARGEST_HEAD + 1]).is_err());
    }

    #[test]
    fn a_header_cannot_start_another_line() {
        let address = Address::parse("ws://tide.example").expect("an address");
        let request = Request::get("").header("X-Note", "low\r\nX-Other: high");
        assert!(Handshake::new(&address, &request).is_err());
    }
}
