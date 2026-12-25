//! HTTP requests and WebSockets through `NSURLSession`.

pub mod websocket;

use std::cell::RefCell;
use std::ffi::c_void;
use std::ptr::NonNull;
use std::sync::{Mutex, MutexGuard, OnceLock, PoisonError};

use aratu_net::{Error, Receive, Request, RequestHandle, Response};
use block2::{DynBlock, RcBlock};
use objc2::rc::Retained;
use objc2::runtime::{Bool, NSObject, ProtocolObject};
use objc2::{AnyThread, DefinedClass, define_class, msg_send};
use objc2_foundation::{
    NSData, NSError, NSHTTPCookieAcceptPolicy, NSHTTPURLResponse, NSMutableURLRequest,
    NSObjectProtocol, NSRange, NSString, NSURL, NSURLCache, NSURLResponse, NSURLSession,
    NSURLSessionConfiguration, NSURLSessionDataDelegate, NSURLSessionDataTask,
    NSURLSessionDelegate, NSURLSessionResponseDisposition, NSURLSessionTask,
    NSURLSessionTaskDelegate,
};

const MEMORY_CACHE_BYTES: usize = 4 << 20;
const DISK_CACHE_BYTES: usize = 64 << 20;

type SharedReceiver = Mutex<Option<Box<dyn Receive>>>;

define_class!(
    // SAFETY: `NSObject` asks nothing of its subclasses, and `ResponseDelegate` has no `Drop`.
    #[unsafe(super(NSObject))]
    #[ivars = SharedReceiver]
    struct ResponseDelegate;

    // SAFETY: the protocol asks nothing.
    unsafe impl NSObjectProtocol for ResponseDelegate {}

    // SAFETY: the protocol asks nothing.
    unsafe impl NSURLSessionDelegate for ResponseDelegate {}

    // SAFETY: the method has the signature of the protocol.
    unsafe impl NSURLSessionTaskDelegate for ResponseDelegate {
        #[unsafe(method(URLSession:task:didCompleteWithError:))]
        fn did_complete(
            &self,
            _session: &NSURLSession,
            _task: &NSURLSessionTask,
            error: Option<&NSError>,
        ) {
            if let Some(receiver) = self.receiver().take() {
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
            if let Some(receiver) = &mut *self.receiver()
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
            _task: &NSURLSessionDataTask,
            data: &NSData,
        ) {
            if let Some(receiver) = &mut *self.receiver() {
                for_each_part(data, |bytes| receiver.data(bytes));
            }
        }
    }
);

impl ResponseDelegate {
    fn new(receiver: Box<dyn Receive>) -> Retained<Self> {
        let this = Self::alloc().set_ivars(Mutex::new(Some(receiver)));
        // SAFETY: `init` of `NSObject` has this signature.
        unsafe { msg_send![super(this), init] }
    }

    fn receiver(&self) -> MutexGuard<'_, Option<Box<dyn Receive>>> {
        self.ivars().lock().unwrap_or_else(PoisonError::into_inner)
    }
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
pub fn send(request: Request, receiver: Box<dyn Receive>) -> RequestHandle {
    let Some(url_request) = url_request(&request) else {
        receiver.end(Err(Error::InvalidUrl(request.url)));
        return RequestHandle::done();
    };
    let task = session().dataTaskWithRequest(&url_request);
    let delegate = ResponseDelegate::new(receiver);
    task.setDelegate(Some(ProtocolObject::from_ref(&*delegate)));
    task.resume();
    RequestHandle::new(move || task.cancel())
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

fn url_request(request: &Request) -> Option<Retained<NSMutableURLRequest>> {
    let url = NSURL::URLWithString(&NSString::from_str(&request.url))?;
    url.host()?;
    let url_request = NSMutableURLRequest::requestWithURL(&url);
    url_request.setHTTPMethod(&NSString::from_str(request.method.name()));
    url_request.setTimeoutInterval(request.timeout.as_secs_f64());
    for (name, value) in &request.headers {
        let [name, value] = [name, value].map(|text| NSString::from_str(text));
        url_request.addValue_forHTTPHeaderField(&value, &name);
    }
    if !request.body.is_empty() {
        url_request.setHTTPBody(Some(&NSData::with_bytes(&request.body)));
    }
    Some(url_request)
}

fn head_of(response: &NSHTTPURLResponse) -> Response {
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

fn to_error(error: &NSError) -> Error {
    match error.code() {
        -1_002 | -1_000 => Error::InvalidUrl(error.localizedDescription().to_string()),
        -1_001 => Error::TimedOut,
        -1_006..=-1_003 | -1_009 | -1_020..=-1_018 => Error::Unreachable,
        -1_206..=-1_200 | -1_022 => Error::Untrusted,
        _ => Error::Other(error.localizedDescription().to_string()),
    }
}
