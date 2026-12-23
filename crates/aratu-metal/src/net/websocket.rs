//! WebSockets through `NSURLSessionWebSocketTask`.

use std::sync::{Mutex, MutexGuard, PoisonError};

use aratu_net::websocket::{Address, LARGEST_MESSAGE, Listen, Message, Socket};
use aratu_net::{Error, Request};
use block2::RcBlock;
use objc2::rc::Retained;
use objc2::runtime::{NSObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, Message as _, define_class, msg_send};
use objc2_foundation::{
    NSData, NSError, NSObjectProtocol, NSString, NSURLSession, NSURLSessionDelegate,
    NSURLSessionTask, NSURLSessionTaskDelegate, NSURLSessionWebSocketCloseCode,
    NSURLSessionWebSocketDelegate, NSURLSessionWebSocketMessage, NSURLSessionWebSocketTask,
};

use super::{session, to_error, url_request};

type SharedListener = Mutex<Option<Box<dyn Listen>>>;

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses, and `SocketDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = SharedListener]
    struct SocketDelegate;

    // SAFETY: the protocol asks nothing.
    unsafe impl NSObjectProtocol for SocketDelegate {}

    // SAFETY: the protocol asks nothing.
    unsafe impl NSURLSessionDelegate for SocketDelegate {}

    // SAFETY: the method has the signature of the protocol.
    unsafe impl NSURLSessionTaskDelegate for SocketDelegate {
        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn did_complete(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            error: Option<&NSError>,
        ) {
            self.end(error.map_or(Ok(()), |error| Err(to_error(error))));
        }
    }

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSURLSessionWebSocketDelegate for SocketDelegate {
        #[unsafe(method(URLSession:webSocketTask:didOpenWithProtocol:))]
        fn did_open(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionWebSocketTask,
            _protocol: Option<&NSString>,
        ) {
            if let Some(listener) = &mut *self.listener() {
                listener.open();
            }
            receive_next(task, self.retain());
        }

        #[unsafe(method(URLSession:webSocketTask:didCloseWithCode:reason:))]
        fn did_close(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionWebSocketTask,
            _code: NSURLSessionWebSocketCloseCode,
            _reason: Option<&NSData>,
        ) {
            self.end(Ok(()));
        }
    }
);

impl SocketDelegate {
    fn new(listener: Box<dyn Listen>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Mutex::new(Some(listener)));
        // SAFETY: `init` of `NSObject` has this signature.
        unsafe { msg_send![super(this), init] }
    }

    fn listener(&self) -> MutexGuard<'_, Option<Box<dyn Listen>>> {
        self.ivars().lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn end(&self, result: aratu_net::Result<()>) {
        let listener = self.listener().take();
        if let Some(listener) = listener {
            listener.closed(result);
        }
    }
}

fn receive_next(task: &NSURLSessionWebSocketTask, delegate: Retained<SocketDelegate>) {
    let again = task.retain();
    let receive = move |message: *mut NSURLSessionWebSocketMessage, _error: *mut NSError| {
        // SAFETY: it is a message that lives during the call, or null.
        let Some(message) = (unsafe { message.as_ref() }) else {
            return;
        };
        if let Some(listener) = &mut *delegate.listener() {
            listener.message(to_message(message));
        }
        receive_next(&again, delegate.clone());
    };
    // SAFETY: the block runs on any thread, and what it holds can be sent.
    unsafe { task.receiveMessageWithCompletionHandler(&RcBlock::new(receive)) };
}

fn to_message(message: &NSURLSessionWebSocketMessage) -> Message {
    match message.string() {
        Some(text) => Message::Text(text.to_string()),
        None => Message::Binary(message.data().map_or_else(Vec::new, |data| data.to_vec())),
    }
}

fn to_system_message(message: Message) -> Retained<NSURLSessionWebSocketMessage> {
    let empty = NSURLSessionWebSocketMessage::alloc();
    match message {
        Message::Text(text) => {
            NSURLSessionWebSocketMessage::initWithString(empty, &NSString::from_str(&text))
        }
        Message::Binary(bytes) => {
            NSURLSessionWebSocketMessage::initWithData(empty, &NSData::from_vec(bytes))
        }
    }
}

struct SystemSocket(Option<Retained<NSURLSessionWebSocketTask>>);

impl Socket for SystemSocket {
    fn send(&self, message: Message) {
        let Some(task) = &self.0 else {
            return;
        };
        let message = to_system_message(message);
        let told_by_the_delegate = RcBlock::new(|_error: *mut NSError| ());
        // SAFETY: the block holds nothing.
        unsafe { task.sendMessage_completionHandler(&message, &told_by_the_delegate) };
    }
}

impl Drop for SystemSocket {
    fn drop(&mut self) {
        if let Some(task) = &self.0 {
            task.cancelWithCloseCode_reason(NSURLSessionWebSocketCloseCode::NormalClosure, None);
        }
    }
}

/// Opens a WebSocket; the listener is called on a system thread.
pub fn connect(request: Request, listener: Box<dyn Listen>) -> Box<dyn Socket> {
    let is_valid = Address::parse(&request.url).is_ok();
    let Some(url_request) = url_request(&request).filter(|_| is_valid) else {
        listener.closed(Err(Error::InvalidUrl(request.url)));
        return Box::new(SystemSocket(None));
    };
    let task = session().webSocketTaskWithRequest(&url_request);
    task.setMaximumMessageSize(LARGEST_MESSAGE as isize);
    let delegate = SocketDelegate::new(listener);
    task.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    task.resume();
    Box::new(SystemSocket(Some(task)))
}
