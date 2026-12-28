use std::cell::RefCell;
use std::collections::VecDeque;
use std::rc::Rc;

use aratu_net::websocket::{Listen, Message, Socket};
use aratu_net::{Error, Request, Result};
use aratu_reactive::unowned;

use super::mailbox::Mailbox;
use super::network;
use super::server::{connection_lost, is_offline};
use crate::{WorkGuard, tape, work_guard};

#[derive(Default)]
struct Inbox {
    is_open: bool,
    messages: VecDeque<Message>,
    end: Option<Result<()>>,
}

struct Listener {
    inbox: Mailbox<Inbox>,
    is_connecting: Option<WorkGuard>,
}

impl Listen for Listener {
    fn open(&mut self) {
        self.inbox.update(|inbox| inbox.is_open = true);
        self.is_connecting = None;
    }

    fn message(&mut self, message: Message) {
        self.inbox.update(|inbox| inbox.messages.push_back(message));
    }

    fn closed(self: Box<Self>, result: Result<()>) {
        self.inbox.update(|inbox| inbox.end = Some(result));
    }
}

struct LocalSocket(Mailbox<Inbox>);

impl Socket for LocalSocket {
    fn send(&self, message: Message) {
        self.0.update(|inbox| inbox.messages.push_back(message));
    }
}

impl Drop for LocalSocket {
    fn drop(&mut self) {
        self.0.update(|inbox| {
            inbox.end.get_or_insert(Ok(()));
        });
    }
}

struct Connection {
    socket: RefCell<Option<Box<dyn Socket>>>,
    inbox: Mailbox<Inbox>,
}

/// An open WebSocket. Its clones are the same socket, which closes when the last one is dropped.
#[derive(Clone)]
pub struct WebSocket(Rc<Connection>);

impl std::fmt::Debug for WebSocket {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("WebSocket")
    }
}

type Acceptor = Rc<dyn Fn(&Request, WebSocket) -> Result<()>>;

thread_local! {
    static ACCEPTOR: RefCell<Option<Acceptor>> = const { RefCell::new(None) };
    static ENDS_OF_TEST: RefCell<Vec<Mailbox<Inbox>>> = const { RefCell::new(Vec::new()) };
}

/// Gives the server's end of every WebSocket of this thread to `accept`, for tests. What it spawns
/// outlives the element that connects. Without it, every server is unreachable for a headless app.
pub fn accept_sockets_with(accept: impl Fn(&Request, WebSocket) -> Result<()> + 'static) {
    ACCEPTOR.set(Some(Rc::new(accept)));
}

pub(super) fn lose_connections() {
    for end in ENDS_OF_TEST.take() {
        end.update(|inbox| {
            inbox.end.get_or_insert(Err(connection_lost()));
        });
    }
}

impl WebSocket {
    fn new(socket: Box<dyn Socket>, inbox: Mailbox<Inbox>) -> Self {
        let socket = RefCell::new(Some(socket));
        Self(Rc::new(Connection { socket, inbox }))
    }

    fn pair() -> [Self; 2] {
        let [ours, theirs] = [(), ()].map(|()| Mailbox::new(Inbox::default()));
        ENDS_OF_TEST.with_borrow_mut(|ends| ends.extend([ours.clone(), theirs.clone()]));
        [
            Self::new(Box::new(LocalSocket(theirs.clone())), ours.clone()),
            Self::new(Box::new(LocalSocket(ours)), theirs),
        ]
    }

    /// Connects to a `ws` or `wss` URL, with the headers and the timeout of the request. On Android
    /// the app needs the `INTERNET` permission.
    pub async fn connect(request: impl Into<Request>) -> Result<Self> {
        let request = request.into();
        if let Some(accept) = ACCEPTOR.with_borrow(Clone::clone)
            && !network::is_lost()
        {
            let [ours, theirs] = Self::pair();
            return unowned(|| accept(&request, theirs)).map(|()| ours);
        }
        if is_offline() && !tape::is_playing() {
            return Err(Error::Unreachable);
        }
        let inbox = Mailbox::new(Inbox::default());
        let listener = Listener {
            inbox: inbox.clone(),
            is_connecting: Some(work_guard()),
        };
        let socket = tape::server::connect(request, Box::new(listener), aratu_shell::websocket());
        let socket = Self::new(socket, inbox);
        let opened = socket.0.inbox.wait_for(|inbox| {
            let is_closed = || Err(Error::Other("the server closed it".into()));
            match &inbox.end {
                _ if inbox.is_open => Some(Ok(())),
                Some(end) => Some(end.clone().and_then(|()| is_closed())),
                None => None,
            }
        });
        opened.await?;
        Ok(socket)
    }

    /// Sends a message, after the ones before it. One sent after the end is lost.
    pub fn send(&self, message: impl Into<Message>) {
        if let Some(socket) = &*self.0.socket.borrow() {
            socket.send(message.into());
        }
    }

    /// Returns the next message, waiting for it, or `None` once either side closed the socket.
    pub async fn receive(&self) -> Result<Option<Message>> {
        let next = self.0.inbox.wait_for(|inbox| {
            if let Some(message) = inbox.messages.pop_front() {
                return Some(Ok(Some(message)));
            }
            let end = inbox.end.clone()?;
            Some(end.map(|()| None))
        });
        next.await
    }

    /// Closes the socket. What was already received can still be read.
    pub fn close(&self) {
        let socket = self.0.socket.take();
        drop(socket);
        self.0.inbox.update(|inbox| {
            inbox.end.get_or_insert(Ok(()));
        });
    }
}
