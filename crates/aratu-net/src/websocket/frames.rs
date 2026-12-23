use super::digest::random;
use super::{LARGEST_MESSAGE, Message};
use crate::{Error, Result};

const LARGEST_CONTROL: u64 = 125;

const CONTINUATION: u8 = 0;
const TEXT: u8 = 1;
const BINARY: u8 = 2;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

const FINAL: u8 = 0x80;
const MASKED: u8 = 0x80;
const TWO_BYTE_LENGTH: u8 = 0x7e;
const EIGHT_BYTE_LENGTH: u8 = 0x7f;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Event {
    Message(Message),
    Reply(Vec<u8>),
    Closed,
}

/// Encodes a message as the frame a client sends.
pub fn encode(message: &Message) -> Vec<u8> {
    match message {
        Message::Text(text) => frame(TEXT, text.as_bytes()),
        Message::Binary(bytes) => frame(BINARY, bytes),
    }
}

/// Encodes the last frame of a client, with one of the status codes of RFC 6455.
pub fn close_frame(status: u16) -> Vec<u8> {
    frame(CLOSE, &status.to_be_bytes())
}

fn frame(kind: u8, payload: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::with_capacity(payload.len() + 14);
    bytes.push(FINAL | kind);
    match payload.len() {
        length @ 0..126 => bytes.push(MASKED | length as u8),
        length @ 126..0x1_0000 => {
            bytes.push(MASKED | TWO_BYTE_LENGTH);
            bytes.extend_from_slice(&(length as u16).to_be_bytes());
        }
        length => {
            bytes.push(MASKED | EIGHT_BYTE_LENGTH);
            bytes.extend_from_slice(&(length as u64).to_be_bytes());
        }
    }
    let mask = (random() as u32).to_ne_bytes();
    bytes.extend_from_slice(&mask);
    let start = bytes.len();
    bytes.extend_from_slice(payload);
    for (byte, mask) in bytes[start..].iter_mut().zip(mask.into_iter().cycle()) {
        *byte ^= mask;
    }
    bytes
}

struct FrameHeader {
    kind: u8,
    is_final: bool,
    left: usize,
}

#[derive(Default)]
pub(super) struct Decoder {
    header: Vec<u8>,
    frame: Option<FrameHeader>,
    control: Vec<u8>,
    message: Vec<u8>,
    message_kind: Option<u8>,
    is_closed: bool,
}

fn violation(what: &str) -> Error {
    Error::Other(format!("the server broke the protocol: {what}"))
}

impl Decoder {
    pub(super) fn receive(
        &mut self,
        mut bytes: &[u8],
        mut handle: impl FnMut(Event),
    ) -> Result<()> {
        while !self.is_closed {
            let Some(frame) = &mut self.frame else {
                let Some((byte, rest)) = bytes.split_first() else {
                    break;
                };
                bytes = rest;
                self.header.push(*byte);
                self.frame = self.read_header()?;
                continue;
            };
            let (part, rest) = bytes.split_at(frame.left.min(bytes.len()));
            let payload = if frame.kind >= CLOSE {
                &mut self.control
            } else {
                &mut self.message
            };
            payload.extend_from_slice(part);
            frame.left -= part.len();
            bytes = rest;
            if frame.left > 0 {
                break;
            }
            let (kind, is_final) = (frame.kind, frame.is_final);
            self.frame = None;
            if kind >= CLOSE {
                self.finish_control(kind, &mut handle)?;
            } else if is_final {
                handle(Event::Message(self.finish_message()?));
            }
        }
        Ok(())
    }

    fn read_header(&mut self) -> Result<Option<FrameHeader>> {
        let [first, second, extended @ ..] = &*self.header else {
            return Ok(None);
        };
        let (kind, is_final) = (first & 0x0f, first & FINAL != 0);
        if first & 0x70 != 0 {
            return Err(violation("an extension that was not agreed on"));
        }
        if second & MASKED != 0 {
            return Err(violation("a masked frame"));
        }
        let length = match (second & 0x7f, extended.len()) {
            (TWO_BYTE_LENGTH, 0..2) | (EIGHT_BYTE_LENGTH, 0..8) => return Ok(None),
            (TWO_BYTE_LENGTH | EIGHT_BYTE_LENGTH, _) => extended
                .iter()
                .fold(0, |all, byte| all << 8 | u64::from(*byte)),
            (length, _) => u64::from(length),
        };
        self.header.clear();
        match kind {
            CLOSE | PING | PONG => {
                if !is_final || length > LARGEST_CONTROL {
                    return Err(violation("a control frame in parts"));
                }
            }
            CONTINUATION if self.message_kind.is_none() => {
                return Err(violation("the rest of no message"));
            }
            TEXT | BINARY if self.message_kind.is_some() => {
                return Err(violation("a message inside another"));
            }
            TEXT | BINARY => self.message_kind = Some(kind),
            CONTINUATION => {}
            _ => return Err(violation("an unknown frame")),
        }
        let left = usize::try_from(length).unwrap_or(usize::MAX);
        if left > LARGEST_MESSAGE - self.message.len() {
            return Err(Error::Other("the message is too large".into()));
        }
        if kind < CLOSE {
            self.message.reserve(left.min(1 << 20));
        }
        Ok(Some(FrameHeader {
            kind,
            is_final,
            left,
        }))
    }

    fn finish_control(&mut self, kind: u8, handle: &mut impl FnMut(Event)) -> Result<()> {
        let payload = std::mem::take(&mut self.control);
        match kind {
            PING => handle(Event::Reply(frame(PONG, &payload))),
            CLOSE => {
                self.is_closed = true;
                let has_reason = payload.len() >= 2;
                if payload.len() == 1 || has_reason && str::from_utf8(&payload[2..]).is_err() {
                    return Err(violation("a reason to close that is no text"));
                }
                let status = payload.get(..2).unwrap_or(&[]);
                handle(Event::Reply(frame(CLOSE, status)));
                handle(Event::Closed);
            }
            _ => {}
        }
        Ok(())
    }

    fn finish_message(&mut self) -> Result<Message> {
        let bytes = std::mem::take(&mut self.message);
        if self.message_kind.take() == Some(BINARY) {
            return Ok(Message::Binary(bytes));
        }
        let text = String::from_utf8(bytes).map_err(|_| violation("a text that is not UTF-8"))?;
        Ok(Message::Text(text))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn decode(bytes: &[u8], piece: usize) -> Result<Vec<Event>> {
        let mut decoder = Decoder::default();
        let mut events = Vec::new();
        for piece in bytes.chunks(piece) {
            decoder.receive(piece, |event| events.push(event))?;
        }
        Ok(events)
    }

    fn unmasked(bytes: &[u8]) -> Vec<u8> {
        let extended = match bytes[1] & 0x7f {
            126 => 2,
            127 => 8,
            _ => 0,
        };
        let (head, rest) = bytes.split_at(2 + extended);
        let (mask, payload) = rest.split_at(4);
        let payload = payload.iter().zip(mask.iter().cycle());
        let mut plain = head.to_vec();
        plain[1] &= 0x7f;
        plain.extend(payload.map(|(byte, mask)| byte ^ mask));
        plain
    }

    #[test]
    fn the_examples_of_the_specification_are_read() {
        let hello = Event::Message("Hello".into());
        assert_eq!(decode(b"\x81\x05Hello", 99), Ok(vec![hello.clone()]));
        assert_eq!(decode(b"\x01\x03Hel\x80\x02lo", 99), Ok(vec![hello]));
        let bytes = vec![7; 256];
        let long = [b"\x82\x7e\x01\x00", &*bytes].concat();
        assert_eq!(decode(&long, 99), Ok(vec![Event::Message(bytes.into())]));
        let bytes = vec![7; 0x1_0000];
        let longer = [b"\x82\x7f\0\0\0\0\0\x01\0\0", &*bytes].concat();
        assert_eq!(
            decode(&longer, 9_999),
            Ok(vec![Event::Message(bytes.into())])
        );
    }

    #[test]
    fn what_is_sent_reads_back_in_any_pieces() {
        for length in [0, 1, 125, 126, 127, 65_535, 65_536] {
            for message in [
                Message::Text("é".repeat(length)),
                Message::Binary(vec![9; length]),
            ] {
                let bytes = unmasked(&encode(&message));
                for piece in [1, 3, 4_096] {
                    let events = decode(&bytes, piece);
                    assert_eq!(
                        events,
                        Ok(vec![Event::Message(message.clone())]),
                        "{length}"
                    );
                }
            }
        }
    }

    #[test]
    fn a_ping_between_the_parts_of_a_message_is_answered() {
        let events = decode(b"\x01\x03low\x89\x02hi\x80\x04 six", 1).expect("frames");
        let [Event::Reply(pong), Event::Message(message)] = &*events else {
            panic!("{events:?}");
        };
        assert_eq!(unmasked(pong), b"\x8a\x02hi");
        assert_eq!(*message, "low six".into());
    }

    #[test]
    fn a_close_is_answered_and_ends_the_connection() {
        let events = decode(b"\x88\x05\x03\xe8bye\x81\x03low", 99).expect("frames");
        let [Event::Reply(answer), Event::Closed] = &*events else {
            panic!("{events:?}");
        };
        assert_eq!(unmasked(answer), b"\x88\x02\x03\xe8");
        assert_eq!(unmasked(&close_frame(1_000)), b"\x88\x02\x03\xe8");
        assert_eq!(decode(b"\x88\x00", 99).map(|events| events.len()), Ok(2));
    }

    #[test]
    fn frames_against_the_protocol_are_errors() {
        let wrong: [(&str, &[u8]); 11] = [
            ("a reserved bit", b"\xc1\x00"),
            ("masked", b"\x81\x81\0\0\0\0a"),
            ("the rest of nothing", b"\x80\x00"),
            ("a message inside another", b"\x01\x00\x81\x00"),
            ("an unknown kind", b"\x83\x00"),
            ("a long ping", b"\x89\x7e\x00\x7e"),
            ("a ping in parts", b"\x09\x00"),
            ("a text that is not UTF-8", b"\x81\x01\xff"),
            ("half a status", b"\x88\x01\x03"),
            ("a reason that is not UTF-8", b"\x88\x03\x03\xe8\xff"),
            ("too large", b"\x82\x7f\xff\xff\xff\xff\xff\xff\xff\xff"),
        ];
        for (name, bytes) in wrong {
            assert!(decode(bytes, 1).is_err(), "{name}");
        }
    }
}
