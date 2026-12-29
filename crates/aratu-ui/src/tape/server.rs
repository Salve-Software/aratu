//! What servers answer: each part of it waits at the gate, and comes from the tape as it is played.

use std::cell::RefCell;

use aratu_net::websocket::{Connector, Listen, Message, Socket};
use aratu_net::{Receive, Request, RequestHandle, Response, Result};
use rustc_hash::FxHashMap;

use super::arrivals::Served;
use super::gate::{Pass, Ticket, What};
use super::{is_playing, open, private};
#[cfg(feature = "hosted")]
use crate::apps::Kept;

// A call takes all that waits, so the network never has to.
const ROOM: usize = 1 << 20;

struct Asked {
    _ticket: Ticket,
    _request: Option<RequestHandle>,
}

thread_local! {
    static ASKED: RefCell<FxHashMap<u64, Asked>> = RefCell::default();
}

#[cfg(feature = "hosted")]
pub(super) fn keep_per_app(kept: &mut Kept) {
    kept.ref_cell(&ASKED, FxHashMap::default());
}

pub(super) fn forget_all() {
    drop(ASKED.take());
}

struct Waits(Pass);

impl Receive for Waits {
    fn sent(&mut self, sent: u64, whole: u64) {
        self.0.serve(Served::Sent(sent, whole));
    }

    fn head(&mut self, response: Response) {
        self.0.serve(Served::Head(response));
    }

    fn data(&mut self, bytes: &[u8]) {
        self.0.serve(Served::Data(bytes.to_vec()));
    }

    fn room(&self) -> usize {
        ROOM
    }

    fn end(self: Box<Self>, result: Result<()>) {
        self.0.serve(Served::End(result));
    }
}

impl Listen for Waits {
    fn open(&mut self) {
        self.0.serve(Served::Open);
    }

    fn message(&mut self, message: Message) {
        self.0.serve(Served::Message(message));
    }

    fn closed(self: Box<Self>, result: Result<()>) {
        self.0.serve(Served::End(result));
    }
}

fn receive(receiver: &mut Option<Box<dyn Receive>>, what: What) -> bool {
    let (Some(open), What::Served(served)) = (receiver.as_mut(), what) else {
        return false;
    };
    match served {
        Served::Sent(sent, whole) => open.sent(sent, whole),
        Served::Head(response) => open.head(response),
        Served::Data(bytes) => open.data(&bytes),
        Served::End(result) => {
            if let Some(receiver) = receiver.take() {
                receiver.end(result);
            }
        }
        Served::Open | Served::Message(_) => {}
    }
    true
}

fn listen(listener: &mut Option<Box<dyn Listen>>, what: What) -> bool {
    let (Some(open), What::Served(served)) = (listener.as_mut(), what) else {
        return false;
    };
    match served {
        Served::Open => open.open(),
        Served::Message(message) => open.message(message),
        Served::End(result) => {
            if let Some(listener) = listener.take() {
                listener.closed(result);
            }
        }
        Served::Sent(..) | Served::Head(_) | Served::Data(_) => {}
    }
    true
}

pub(crate) fn ask(
    request: Request,
    receiver: Box<dyn Receive>,
    send: impl FnOnce(Request, Box<dyn Receive>) -> RequestHandle,
) -> RequestHandle {
    if !super::is_on() {
        return send(request, receiver);
    }
    let mut receiver = Some(receiver);
    let name = format!(
        "{} {}",
        request.method.name(),
        private::address(&request.url)
    );
    let (ticket, pass) = open(&name, move |what| receive(&mut receiver, what));
    let door = ticket.door();
    let asked = Asked {
        _ticket: ticket,
        _request: (!is_playing()).then(|| send(request, Box::new(Waits(pass)))),
    };
    ASKED.with_borrow_mut(|all| all.insert(door, asked));
    let forget = move || drop(ASKED.with_borrow_mut(|all| all.remove(&door)));
    RequestHandle::new(|| {}, forget)
}

struct Connected {
    socket: Option<Box<dyn Socket>>,
    _ticket: Ticket,
}

impl Socket for Connected {
    fn send(&self, message: Message) {
        if let Some(socket) = &self.socket {
            socket.send(message);
        }
    }
}

pub(crate) fn connect(
    request: Request,
    listener: Box<dyn Listen>,
    connect: Connector,
) -> Box<dyn Socket> {
    if !super::is_on() {
        return connect(request, listener);
    }
    let mut listener = Some(listener);
    let name = format!("CONNECT {}", private::address(&request.url));
    let (ticket, pass) = open(&name, move |what| listen(&mut listener, what));
    Box::new(Connected {
        socket: (!is_playing()).then(|| connect(request, Box::new(Waits(pass)))),
        _ticket: ticket,
    })
}
