use super::Listen;
use super::frames::{Decoder, Event, close_frame};
use super::handshake::{Address, Handshake};
use crate::{Request, Result};

const PROTOCOL_ERROR: u16 = 1_002;

/// The client's side of the protocol, over a connection that the platform opens.
pub struct Client {
    listener: Option<Box<dyn Listen>>,
    handshake: Option<Handshake>,
    decoder: Decoder,
}

impl Client {
    /// Returns the client and the bytes to send once the connection is open.
    pub fn new(
        address: &Address,
        request: &Request,
        listener: Box<dyn Listen>,
    ) -> Result<(Self, Vec<u8>)> {
        let (handshake, head) = match Handshake::new(address, request) {
            Ok(begun) => begun,
            Err(error) => {
                listener.closed(Err(error.clone()));
                return Err(error);
            }
        };
        let client = Self {
            listener: Some(listener),
            handshake: Some(handshake),
            decoder: Decoder::default(),
        };
        Ok((client, head))
    }

    /// Receives bytes of the connection and gives the ones to answer to `send`. Returns `false` when
    /// the connection has to be closed after them.
    pub fn receive(&mut self, bytes: &[u8], mut send: impl FnMut(Vec<u8>)) -> bool {
        let result = match self.advance(bytes, &mut send) {
            Ok(true) => return true,
            Ok(false) => Ok(()),
            Err(error) => {
                send(close_frame(PROTOCOL_ERROR));
                Err(error)
            }
        };
        self.end(result);
        false
    }

    /// Tells the listener that the connection ended, unless it knows.
    pub fn end(&mut self, result: Result<()>) {
        if let Some(listener) = self.listener.take() {
            listener.closed(result);
        }
    }

    fn advance(&mut self, bytes: &[u8], send: &mut impl FnMut(Vec<u8>)) -> Result<bool> {
        let Some(listener) = &mut self.listener else {
            return Ok(false);
        };
        let after;
        let mut bytes = bytes;
        if let Some(handshake) = &mut self.handshake {
            let Some(rest) = handshake.receive(bytes)? else {
                return Ok(true);
            };
            after = rest;
            bytes = &after;
            self.handshake = None;
            listener.open();
        }
        let mut goes_on = true;
        self.decoder.receive(bytes, |event| match event {
            Event::Message(message) => listener.message(message),
            Event::Reply(bytes) => send(bytes),
            Event::Closed => goes_on = false,
        })?;
        Ok(goes_on)
    }
}

#[cfg(test)]
mod tests {
    use std::sync::mpsc::{Receiver, Sender, channel};

    use super::super::Message;
    use super::super::digest::accept_key;
    use super::*;
    use crate::Error;

    #[derive(Debug, PartialEq)]
    enum Told {
        Open,
        Message(Message),
        Closed(Result<()>),
    }

    struct Listener(Sender<Told>);

    impl Listen for Listener {
        fn open(&mut self) {
            self.0.send(Told::Open).expect("a receiver");
        }

        fn message(&mut self, message: Message) {
            self.0.send(Told::Message(message)).expect("a receiver");
        }

        fn closed(self: Box<Self>, result: Result<()>) {
            self.0.send(Told::Closed(result)).expect("a receiver");
        }
    }

    fn connect() -> (Client, Receiver<Told>, Vec<u8>) {
        let address = Address::parse("ws://tide.example").expect("an address");
        let (sender, told) = channel();
        let listener = Box::new(Listener(sender));
        let begun = Client::new(&address, &Request::get(""), listener);
        let (client, head) = begun.expect("a client");
        let head = String::from_utf8(head).expect("a text");
        let key = head.split("Sec-WebSocket-Key: ").nth(1).expect("a key");
        let accepted = accept_key(key.split("\r\n").next().unwrap_or(""));
        let answer = format!(
            "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
             Sec-WebSocket-Accept: {accepted}\r\n\r\n"
        );
        (client, told, answer.into_bytes())
    }

    #[test]
    fn the_listener_hears_what_follows_the_handshake() {
        let (mut client, told, answer) = connect();
        let mut sent = Vec::new();
        let bytes = [&*answer, b"\x81\x03low\x89\x00"].concat();
        assert!(client.receive(&bytes, |bytes| sent.push(bytes)));
        assert_eq!(
            told.try_iter().collect::<Vec<_>>(),
            [Told::Open, Told::Message("low".into())]
        );
        assert_eq!(sent.len(), 1, "the answer to the ping");

        assert!(!client.receive(b"\x88\x00\x81\x03low", |bytes| sent.push(bytes)));
        assert_eq!(told.try_iter().collect::<Vec<_>>(), [Told::Closed(Ok(()))]);
        assert_eq!(sent.len(), 2, "the answer to the close");
        client.end(Err(Error::Unreachable));
        assert!(!client.receive(b"\x81\x03low", |_| panic!("it is over")));
    }

    #[test]
    fn a_broken_protocol_closes_the_connection_with_a_reason() {
        let (mut client, told, answer) = connect();
        assert!(client.receive(&answer, |_| panic!("nothing to answer")));
        let mut sent = Vec::new();
        assert!(!client.receive(b"\xff\x00", |bytes| sent.push(bytes)));
        assert_eq!(sent.len(), 1);
        let told = told.try_iter().last();
        assert!(
            matches!(told, Some(Told::Closed(Err(Error::Other(_))))),
            "{told:?}"
        );
    }
    #[test]
    fn damaged_frames_end_in_an_error_or_in_messages() {
        let frames = b"\x01\x03low\x89\x02hi\x80\x04 six\x82\x7e\x00\x80";
        let frames = [&frames[..], &[7; 128], b"\x88\x05\x03\xe8bye"].concat();
        aratu_damage::read_damaged(&frames, |frames| {
            let (mut client, told, answer) = connect();
            assert!(client.receive(&answer, |_| ()));
            let _is_open = frames.chunks(5).all(|piece| client.receive(piece, |_| ()));
            client.end(Ok(()));
            assert!(matches!(told.try_iter().last(), Some(Told::Closed(_))));
        });
    }
}
