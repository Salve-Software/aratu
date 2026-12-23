use std::io::{self, Read, Write};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::sync::mpsc::{self, Receiver, channel};
use std::time::Duration;

use super::TIMEOUT;
use super::server::{ReceivedRequest, Server};
use crate::websocket::digest::accept_key;
use crate::websocket::{Connector, Listen, Message, Socket};
use crate::{Error, Request, Result};

const TEXT: u8 = 1;
const CLOSE: u8 = 8;
const PING: u8 = 9;
const PONG: u8 = 10;

struct Frame {
    kind: u8,
    payload: Vec<u8>,
}

impl Frame {
    fn read(reader: &mut impl Read) -> io::Result<Self> {
        let mut head = [0; 2];
        reader.read_exact(&mut head)?;
        assert_eq!(head[0] & 0xf0, 0x80, "a whole message in a frame");
        assert_eq!(head[1] & 0x80, 0x80, "a client masks its frames");
        let mut length = u64::from(head[1] & 0x7f);
        if length >= 126 {
            let mut extended = [0; 8];
            let size = if length == 126 { 2 } else { 8 };
            reader.read_exact(&mut extended[8 - size..])?;
            length = u64::from_be_bytes(extended);
        }
        let mut mask = [0; 4];
        reader.read_exact(&mut mask)?;
        let mut payload = vec![0; length as usize];
        reader.read_exact(&mut payload)?;
        for (byte, mask) in payload.iter_mut().zip(mask.iter().cycle()) {
            *byte ^= mask;
        }
        let kind = head[0] & 0x0f;
        Ok(Self { kind, payload })
    }

    fn write(&self, writer: &mut impl Write) -> io::Result<()> {
        let mut bytes = vec![0x80 | self.kind];
        match self.payload.len() {
            length @ 0..126 => bytes.push(length as u8),
            length @ 126..0x1_0000 => {
                bytes.push(126);
                bytes.extend_from_slice(&(length as u16).to_be_bytes());
            }
            length => {
                bytes.push(127);
                bytes.extend_from_slice(&(length as u64).to_be_bytes());
            }
        }
        bytes.extend_from_slice(&self.payload);
        writer.write_all(&bytes)
    }
}

pub(super) fn serve(
    request: &ReceivedRequest,
    reader: &mut impl Read,
    writer: &mut TcpStream,
) -> io::Result<()> {
    if request.path() == "/refused" {
        return writer.write_all(b"HTTP/1.1 403 Forbidden\r\nContent-Length: 0\r\n\r\n");
    }
    let accepted = accept_key(request.header("sec-websocket-key").unwrap_or(""));
    let head = format!(
        "HTTP/1.1 101 Switching Protocols\r\nUpgrade: websocket\r\nConnection: Upgrade\r\n\
         Sec-WebSocket-Accept: {accepted}\r\n\r\n"
    );
    writer.write_all(head.as_bytes())?;
    let send = |kind: u8, payload: &[u8], writer: &mut TcpStream| {
        let payload = payload.to_vec();
        Frame { kind, payload }.write(writer)
    };
    match request.path() {
        "/pinging" => send(PING, b"tide", writer)?,
        "/note" => {
            let note = request.header("x-note").unwrap_or("");
            send(TEXT, note.as_bytes(), writer)?;
        }
        "/closing" => send(CLOSE, &1_000_u16.to_be_bytes(), writer)?,
        "/lost" => return writer.shutdown(Shutdown::Both),
        _ => {}
    }
    loop {
        let frame = Frame::read(reader)?;
        match frame.kind {
            CLOSE => {
                let _the_client_may_be_gone = frame.write(writer);
                return Ok(());
            }
            PONG => send(TEXT, &frame.payload, writer)?,
            _ => frame.write(writer)?,
        }
    }
}

#[derive(Debug, PartialEq)]
enum Told {
    Open,
    Message(Message),
    Closed(Result<()>),
}

struct Listener(mpsc::Sender<Told>);

impl Listen for Listener {
    fn open(&mut self) {
        let _ = self.0.send(Told::Open);
    }

    fn message(&mut self, message: Message) {
        let _ = self.0.send(Told::Message(message));
    }

    fn closed(self: Box<Self>, result: Result<()>) {
        let _ = self.0.send(Told::Closed(result));
    }
}

fn start(connect: Connector, request: Request) -> (Box<dyn Socket>, Receiver<Told>) {
    let (sender, told) = channel();
    (connect(request, Box::new(Listener(sender))), told)
}

fn next(told: &Receiver<Told>) -> Told {
    told.recv_timeout(TIMEOUT).expect("an event")
}

fn open(connect: Connector, request: Request) -> (Box<dyn Socket>, Receiver<Told>) {
    let (socket, told) = start(connect, request);
    assert_eq!(next(&told), Told::Open);
    (socket, told)
}

pub fn messages_arrive_whole_and_in_order(connect: Connector) {
    let server = Server::new();
    let (socket, told) = open(connect, server.socket_url("/echo").into());
    let messages: [Message; 6] = [
        "low at six".into(),
        "".into(),
        vec![0, 255, 7].into(),
        vec![9; 300].into(),
        "é".repeat(100_000).into(),
        vec![5; 3 << 20].into(),
    ];
    for message in &messages {
        socket.send(message.clone());
    }
    for message in messages {
        assert!(next(&told) == Told::Message(message));
    }
}

pub fn the_server_receives_the_headers_of_a_socket(connect: Connector) {
    let server = Server::new();
    let request = Request::get(server.socket_url("/note?at=6")).header("X-Note", "low");
    let (_socket, told) = open(connect, request);
    assert_eq!(next(&told), Told::Message("low".into()));
    assert_eq!(server.received()[0].line, "GET /note?at=6 HTTP/1.1");
}

pub fn a_ping_is_answered(connect: Connector) {
    let server = Server::new();
    let (_socket, told) = open(connect, server.socket_url("/pinging").into());
    assert_eq!(next(&told), Told::Message("tide".into()));
}

pub fn a_socket_the_server_closes_ends_without_an_error(connect: Connector) {
    let server = Server::new();
    let (_socket, told) = open(connect, server.socket_url("/closing").into());
    assert_eq!(next(&told), Told::Closed(Ok(())));
}

pub fn a_socket_whose_connection_is_lost_ends_with_an_error(connect: Connector) {
    let server = Server::new();
    let (_socket, told) = open(connect, server.socket_url("/lost").into());
    let end = next(&told);
    assert!(matches!(end, Told::Closed(Err(_))), "{end:?}");
}

pub fn a_dropped_socket_is_closed(connect: Connector) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    let (sender, last) = channel();
    std::thread::spawn(move || {
        let (mut stream, _) = listener.accept().expect("a client");
        let mut reader = io::BufReader::new(stream.try_clone().expect("the stream"));
        let request = ReceivedRequest::read(&mut reader).expect("a request");
        let served = serve(&request, &mut reader, &mut stream);
        sender.send(served).expect("a receiver");
    });
    let (socket, told) = open(connect, format!("ws://127.0.0.1:{port}/").into());
    socket.send("low".into());
    assert_eq!(next(&told), Told::Message("low".into()));
    drop(socket);
    let served = last.recv_timeout(TIMEOUT);
    let served = served.expect("the end of the connection");
    assert!(served.is_ok(), "the server is not told: {served:?}");
}

pub fn a_server_that_refuses_a_socket_is_an_error(connect: Connector) {
    let server = Server::new();
    let (_socket, told) = start(connect, server.socket_url("/refused").into());
    let end = next(&told);
    assert!(matches!(end, Told::Closed(Err(Error::Other(_)))), "{end:?}");
}

pub fn a_socket_to_a_missing_server_is_unreachable(connect: Connector) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    drop(listener);
    let (_socket, told) = start(connect, format!("ws://127.0.0.1:{port}/").into());
    assert_eq!(next(&told), Told::Closed(Err(Error::Unreachable)));
}

pub fn a_socket_to_an_invalid_url_is_rejected(connect: Connector) {
    for url in ["", "tide", "ws://", "https://tide.example/"] {
        let (_socket, told) = start(connect, url.into());
        let end = next(&told);
        let is_rejected = matches!(end, Told::Closed(Err(Error::InvalidUrl(_))));
        assert!(is_rejected, "{url}: {end:?}");
    }
}

pub fn a_silent_socket_stays_open(connect: Connector) {
    let server = Server::new();
    let request = Request::get(server.socket_url("/echo")).timeout(Duration::from_secs(1));
    let (socket, told) = open(connect, request);
    std::thread::sleep(Duration::from_secs(3));
    socket.send("still here".into());
    assert_eq!(next(&told), Told::Message("still here".into()));
}
