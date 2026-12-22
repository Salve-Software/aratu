//! HTTP requests through `NSURLSession`.

use std::sync::{Mutex, OnceLock, PoisonError};

use aratu_net::{Answer, Callback, Error, Request, RequestHandle, Response};
use block2::RcBlock;
use objc2::AnyThread;
use objc2::rc::Retained;
use objc2_foundation::{
    NSData, NSError, NSHTTPCookieAcceptPolicy, NSHTTPURLResponse, NSMutableURLRequest, NSString,
    NSURL, NSURLCache, NSURLResponse, NSURLSession, NSURLSessionConfiguration,
};

const MEMORY_CACHE_BYTES: usize = 4 << 20;
const DISK_CACHE_BYTES: usize = 64 << 20;

/// Sends a request; the callback runs on a system thread.
pub fn send(request: Request, hear: Callback) -> RequestHandle {
    let Some(asked) = url_request(&request) else {
        hear(Err(Error::Address(request.url)));
        return RequestHandle::done();
    };
    let hear = Mutex::new(Some(hear));
    let heard = RcBlock::new(
        move |body: *mut NSData, response: *mut NSURLResponse, error: *mut NSError| {
            let hear = hear.lock().unwrap_or_else(PoisonError::into_inner).take();
            if let Some(hear) = hear {
                // SAFETY: each is an object that lives during the call, or null.
                let (body, response, error) =
                    unsafe { (body.as_ref(), response.as_ref(), error.as_ref()) };
                hear(answer(body, response, error));
            }
        },
    );
    // SAFETY: the block runs on any thread and holds only a `Mutex` of a `Send` closure.
    let task = unsafe { session().dataTaskWithRequest_completionHandler(&asked, &heard) };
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
    let asked = NSMutableURLRequest::requestWithURL(&url);
    asked.setHTTPMethod(&NSString::from_str(request.method.name()));
    asked.setTimeoutInterval(request.timeout.as_secs_f64());
    for (name, value) in &request.headers {
        let [name, value] = [name, value].map(|text| NSString::from_str(text));
        asked.addValue_forHTTPHeaderField(&value, &name);
    }
    if !request.body.is_empty() {
        asked.setHTTPBody(Some(&NSData::with_bytes(&request.body)));
    }
    Some(asked)
}

fn answer(
    body: Option<&NSData>,
    response: Option<&NSURLResponse>,
    error: Option<&NSError>,
) -> Answer {
    if let Some(error) = error {
        return Err(to_error(error));
    }
    let response = response.and_then(|response| response.downcast_ref::<NSHTTPURLResponse>());
    let Some(response) = response else {
        return Err(Error::Broken("an answer that is not of HTTP".into()));
    };
    let (names, values) = response.allHeaderFields().to_vecs();
    let headers = names.iter().zip(&values).filter_map(|(name, value)| {
        let [name, value] = [name, value].map(|text| text.downcast_ref::<NSString>());
        Some((name?.to_string(), value?.to_string()))
    });
    Ok(Response {
        status: u16::try_from(response.statusCode()).unwrap_or(0),
        headers: headers.collect(),
        body: body.map_or_else(Vec::new, NSData::to_vec),
    })
}

fn to_error(error: &NSError) -> Error {
    match error.code() {
        -1_002 | -1_000 => Error::Address(error.localizedDescription().to_string()),
        -1_001 => Error::TimedOut,
        -1_006..=-1_003 | -1_009 | -1_020..=-1_018 => Error::Unreachable,
        -1_206..=-1_200 | -1_022 => Error::Untrusted,
        _ => Error::Broken(error.localizedDescription().to_string()),
    }
}
