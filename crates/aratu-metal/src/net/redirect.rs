use objc2::rc::Retained;
use objc2_foundation::{
    NSHTTPURLResponse, NSMutableCopying, NSMutableURLRequest, NSString, NSURL, NSURLRequest,
};

const CREDENTIALS: [&str; 2] = ["Authorization", "Cookie"];
const ABOUT_THE_BODY: [&str; 5] = [
    "Content-Type",
    "Content-Length",
    "Content-Encoding",
    "Content-Language",
    "Content-Location",
];

#[derive(PartialEq)]
struct Server {
    scheme: String,
    host: String,
    port: Option<isize>,
}

impl Server {
    fn of(url: &NSURL) -> Option<Self> {
        let scheme = url.scheme()?.to_string().to_lowercase();
        let usual_port = match &*scheme {
            "http" => Some(80),
            "https" => Some(443),
            _ => None,
        };
        let port = url.port().map(|port| port.integerValue());
        Some(Self {
            host: url.host()?.to_string().to_lowercase(),
            port: port.or(usual_port),
            scheme,
        })
    }
}

pub(super) fn leaves_server(response: &NSHTTPURLResponse, next: &NSURLRequest) -> bool {
    let from = response.URL().and_then(|url| Server::of(&url));
    let to = next.URL().and_then(|url| Server::of(&url));
    from.is_none() || from != to
}

pub(super) fn restored(
    next: &NSURLRequest,
    original: Option<Retained<NSURLRequest>>,
    keeps_credentials: bool,
) -> Retained<NSMutableURLRequest> {
    let next = next.mutableCopy();
    let Some(original) = original else {
        return next;
    };
    for name in CREDENTIALS.map(NSString::from_str) {
        let own = original.valueForHTTPHeaderField(&name);
        let value = own.filter(|_| keeps_credentials);
        next.setValue_forHTTPHeaderField(value.as_deref(), &name);
    }
    if Some(next.HTTPMethod()) != original.HTTPMethod() {
        for name in ABOUT_THE_BODY.map(NSString::from_str) {
            next.setValue_forHTTPHeaderField(None, &name);
        }
    }
    next
}
