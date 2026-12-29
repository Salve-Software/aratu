//! HTTP requests and WebSockets through `NSURLSession`.

#[cfg(target_os = "ios")]
pub mod background;
mod body;
pub mod monitor;
mod redirect;
pub mod websocket;

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Arc, Mutex, MutexGuard, OnceLock, PoisonError};

use aratu_net::{Error, Receive, Request, RequestHandle, Response};
use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{
    NSData, NSError, NSHTTPCookieAcceptPolicy, NSHTTPURLResponse, NSMutableURLRequest,
    NSObjectProtocol, NSRange, NSString, NSURL, NSURLCache, NSURLRequest, NSURLResponse,
    NSURLSession, NSURLSessionConfiguration, NSURLSessionDataDelegate, NSURLSessionDataTask,
    NSURLSessionDelegate, NSURLSessionResponseDisposition, NSURLSessionTask,
    NSURLSessionTaskDelegate,
};

const MEMORY_CACHE_BYTES: usize = 4 << 20;
const DISK_CACHE_BYTES: usize = 64 << 20;

struct Transfer {
    receiver: Option<Box<dyn Receive>>,
    is_suspended: bool,
    has_left_its_server: bool,
}

type SharedTransfer = Arc<Mutex<Transfer>>;

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses, and `ResponseDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = SharedTransfer]
    struct ResponseDelegate;

    // SAFETY: the protocol asks nothing.
    unsafe impl NSObjectProtocol for ResponseDelegate {}

    // SAFETY: the protocol asks nothing.
    unsafe impl NSURLSessionDelegate for ResponseDelegate {}

    // SAFETY: the method has the signature of the protocol.
    unsafe impl NSURLSessionTaskDelegate for ResponseDelegate {
        #[unsafe(method(URLSession:task:willPerformHTTPRedirection:newRequest:completionHandler:))]
        fn will_redirect(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionTask,
            response: &NSHTTPURLResponse,
            request: &NSURLRequest,
            answer: &DynBlock<dyn Fn(*mut NSURLRequest)>,
        ) {
            let mut transfer = lock(self.ivars());
            transfer.has_left_its_server |= redirect::leaves_server(response, request);
            let keeps_credentials = !transfer.has_left_its_server;
            drop(transfer);
            let next = redirect::restored(request, task.originalRequest(), keeps_credentials);
            answer.call((Retained::as_ptr(&next).cast_mut().cast(),));
        }

        #[unsafe(method(URLSession:task:didSendBodyData:totalBytesSent:totalBytesExpectedToSend:))]
        fn did_send(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            _bytes: i64,
            sent: i64,
            whole: i64,
        ) {
            if let Some(receiver) = &mut lock(self.ivars()).receiver {
                receiver.sent(sent.cast_unsigned(), whole.cast_unsigned());
            }
        }

        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn did_complete(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            error: Option<&NSError>,
        ) {
            if let Some(receiver) = lock(self.ivars()).receiver.take() {
                receiver.end(error.map_or(Ok(()), |error| Err(to_error(error))));
            }
        }
    }

    // SAFETY: the methods have the signatures of the protocol.
    unsafe impl NSURLSessionDataDelegate for ResponseDelegate {
        #[unsafe(method(URLSession:dataTask:didReceiveResponse:completionHandler:))]
        fn did_receive_response(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionDataTask,
            response: &NSURLResponse,
            answer: &DynBlock<dyn Fn(NSURLSessionResponseDisposition)>,
        ) {
            if let Some(receiver) = &mut lock(self.ivars()).receiver
                && let Some(response) = response.downcast_ref::<NSHTTPURLResponse>()
            {
                receiver.head(head_of(response));
            }
            answer.call((NSURLSessionResponseDisposition::Allow,));
        }

        #[unsafe(method(URLSession:dataTask:didReceiveData:))]
        fn did_receive_data(
            &self,
            _session: &NSURLSession,
            task: &NSURLSessionDataTask,
            data: &NSData,
        ) {
            let mut transfer = lock(self.ivars());
            let Some(receiver) = &mut transfer.receiver else {
                return;
            };
            for_each_part(data, |bytes| receiver.data(bytes));
            if receiver.room() == 0 && !transfer.is_suspended {
                transfer.is_suspended = true;
                task.suspend();
            }
        }
    }
);

impl ResponseDelegate {
    fn new(transfer: SharedTransfer) -> Retained<Self> {
        let this = Self::alloc().set_ivars(transfer);
        // SAFETY: `init` of `NSObject` has this signature.
        unsafe { msg_send![super(this), init] }
    }
}

fn lock(transfer: &SharedTransfer) -> MutexGuard<'_, Transfer> {
    transfer.lock().unwrap_or_else(PoisonError::into_inner)
}

fn for_each_part(data: &NSData, handle: impl FnMut(&[u8])) {
    let handle = RefCell::new(handle);
    let each = |bytes: NonNull<c_void>, range: NSRange, _stop: NonNull<Bool>| {
        // SAFETY: `NSData` gives as many readable bytes as the range is long, during the call.
        let bytes = unsafe { std::slice::from_raw_parts(bytes.cast().as_ptr(), range.length) };
        (handle.borrow_mut())(bytes);
    };
    data.enumerateByteRangesUsingBlock(&RcBlock::new(each));
}

/// Sends a request; the receiver is called on a system thread.
pub fn send(mut request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    let Some(url_request) = url_request(&request) else {
        receiver.end(Err(Error::InvalidUrl(request.url)));
        return RequestHandle::done();
    };
    match request.take_body().and_then(body::data_of) {
        Ok(None) => {}
        Ok(Some(data)) => url_request.setHTTPBody(Some(&data)),
        Err(error) => {
            receiver.end(Err(error));
            return RequestHandle::done();
        }
    }
    let task = session().dataTaskWithRequest(&url_request);
    let transfer = Arc::new(Mutex::new(Transfer {
        receiver: Some(receiver),
        is_suspended: false,
        has_left_its_server: false,
    }));
    let delegate = ResponseDelegate::new(Arc::clone(&transfer));
    task.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    task.resume();
    let suspended = task.clone();
    RequestHandle::new(move || resume(&suspended, &transfer), move || task.cancel())
}

fn resume(task: &NSURLSessionDataTask, transfer: &SharedTransfer) {
    let mut transfer = lock(transfer);
    if transfer.is_suspended {
        transfer.is_suspended = false;
        task.resume();
    }
}

fn session() -> &'static NSURLSession {
    static SESSION: OnceLock<Retained<NSURLSession>> = OnceLock::new();
    SESSION.get_or_init(|| {
        let settings = NSURLSessionConfiguration::defaultSessionConfiguration();
        settings.setHTTPShouldSetCookies(false);
        settings.setHTTPCookieAcceptPolicy(NSHTTPCookieAcceptPolicy::Never);
        let cache = NSURLCache::initWithMemoryCapacity_diskCapacity_directoryURL(
            NSURLCache::alloc(),
            MEMORY_CACHE_BYTES,
            DISK_CACHE_BYTES,
            None,
        );
        settings.setURLCache(Some(&cache));
        NSURLSession::sessionWithConfiguration(&settings)
    })
}

/// Returns a request of the system without its body, if it has a valid address.
pub fn url_request(request: &Request) -> Option<Retained<NSMutableURLRequest>> {
    let url = NSURL::URLWithString(&NSString::from_str(&request.url))?;
    url.host()?;
    let url_request = NSMutableURLRequest::requestWithURL(&url);
    url_request.setHTTPMethod(&NSString::from_str(request.method.name()));
    url_request.setTimeoutInterval(request.timeout.as_secs_f64());
    for (name, value) in request.sent_headers() {
        let [name, value] = [name, value].map(NSString::from_str);
        url_request.addValue_forHTTPHeaderField(&value, &name);
    }
    Some(url_request)
}

/// Returns what the system knows of an answer, which is all but its body.
pub fn head_of(response: &NSHTTPURLResponse) -> Response {
    let url = response.URL().and_then(|url| url.absoluteString());
    let (names, values) = response.allHeaderFields().to_vecs();
    let headers = names.iter().zip(&values).filter_map(|(name, value)| {
        let [name, value] = [name, value].map(|text| text.downcast_ref::<NSString>());
        Some((name?.to_string(), value?.to_string()))
    });
    Response {
        status: u16::try_from(response.statusCode()).unwrap_or(0),
        url: url.map_or_else(String::new, |url| url.to_string()),
        headers: headers.collect(),
        body: Vec::new(),
    }
}

/// Returns why a request failed.
pub fn to_error(error: &NSError) -> Error {
    match error.code() {
        -1_002 | -1_000 => Error::InvalidUrl(error.localizedDescription().to_string()),
        -1_001 => Error::TimedOut,
        -1_006 | -1_004 | -1_003 | -1_009 | -1_020..=-1_018 => Error::Unreachable,
        -1_206..=-1_200 | -1_022 => Error::Untrusted,
        _ => Error::Other(error.localizedDescription().to_string()),
    }
}
