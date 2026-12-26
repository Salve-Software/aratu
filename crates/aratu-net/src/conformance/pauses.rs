use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};

use super::TIMEOUT;
use super::requests::fetch;
use super::server::{HUGE, Server};
use crate::{Receive, RequestHandle, Response, Result, Sender, collect};

const MANY: usize = 20;
const ROOM: usize = 1 << 20;

struct Valve {
    receiver: Box<dyn Receive>,
    is_open: Arc<AtomicBool>,
}

impl Receive for Valve {
    fn head(&mut self, response: Response) {
        self.receiver.head(response);
    }

    fn data(&mut self, bytes: &[u8]) {
        self.receiver.data(bytes);
    }

    fn room(&self) -> usize {
        if self.is_open.load(Ordering::Relaxed) {
            usize::MAX
        } else {
            0
        }
    }

    fn end(self: Box<Self>, result: Result<()>) {
        self.receiver.end(result);
    }
}

struct Paused {
    handle: RequestHandle,
    is_open: Arc<AtomicBool>,
    received: Receiver<Result<Response>>,
}

impl Paused {
    fn start(send: Sender, server: &Server) -> Self {
        let (results, received) = channel();
        let callback = move |result| drop(results.send(result));
        let is_open = Arc::default();
        let valve = Valve {
            receiver: collect(Box::new(callback)),
            is_open: Arc::clone(&is_open),
        };
        Self {
            handle: send(server.url("/huge").into(), Box::new(valve)),
            is_open,
            received,
        }
    }
}

pub fn a_full_receiver_stops_the_server_until_it_resumes(send: Sender) {
    let server = Server::new();
    let request = Paused::start(send, &server);
    let written = server.written_before_a_stall();
    assert!(written < HUGE / 2, "the server wrote {written} bytes");
    request.is_open.store(true, Ordering::Relaxed);
    request.handle.resume();
    let result = request.received.recv_timeout(TIMEOUT).expect("a result");
    assert_eq!(result.expect("a response").body.len(), HUGE);
}

pub fn requests_that_pause_leave_room_for_others(send: Sender) {
    let [server, other] = [Server::new(), Server::new()];
    let _paused: Vec<_> = (0..MANY).map(|_| Paused::start(send, &server)).collect();
    server.written_before_a_stall();
    let response = fetch(send, other.url("/hello").into()).expect("a response");
    assert_eq!(response.body, b"tide");
}

struct Tank(Arc<AtomicUsize>);

impl Receive for Tank {
    fn head(&mut self, _response: Response) {}

    fn data(&mut self, bytes: &[u8]) {
        self.0.fetch_add(bytes.len(), Ordering::Relaxed);
    }

    fn room(&self) -> usize {
        ROOM.saturating_sub(self.0.load(Ordering::Relaxed))
    }

    fn end(self: Box<Self>, _result: Result<()>) {}
}

/// Checks what a body that nobody reads takes, on a system that reads in parts of a known size.
pub fn a_receiver_gets_its_room_and_at_most(more: usize, send: Sender) {
    let server = Server::new();
    let received = Arc::default();
    let tank = Box::new(Tank(Arc::clone(&received)));
    let _request = send(server.url("/huge").into(), tank);
    server.written_before_a_stall();
    let received = received.load(Ordering::Relaxed);
    let most = ROOM + more;
    assert!((ROOM..=most).contains(&received), "it got {received} bytes");
}
