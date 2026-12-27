use std::net::TcpListener;
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, channel};
use std::time::Duration;

use super::TIMEOUT;
use super::server::{LARGE, SLOW_UPLOAD, Server};
use crate::{Error, Method, Receive, Request, RequestHandle, Response, Result, Sender, collect};

fn start(send: Sender, request: Request) -> (RequestHandle, Receiver<Result<Response>>) {
    let (results, received) = channel();
    let callback = move |result| drop(results.send(result));
    let handle = send(request, collect(Box::new(callback)));
    (handle, received)
}

pub(super) fn fetch(send: Sender, request: Request) -> Result<Response> {
    let (_handle, received) = start(send, request);
    received.recv_timeout(TIMEOUT).expect("a result")
}

pub fn a_response_has_its_status_headers_and_body(send: Sender) {
    let server = Server::new();
    let url = server.url("/hello");
    let response = fetch(send, url.clone().into()).expect("a response");
    assert_eq!((response.status, response.is_ok()), (200, true));
    assert_eq!(response.url, url);
    assert_eq!(response.header("x-tide"), Some("low"));
    assert_eq!(response.header("ETag"), Some("\"a\""));
    assert_eq!(response.text().as_deref(), Ok("tide"));
}

pub fn the_server_receives_the_request_as_written(send: Sender) {
    let server = Server::new();
    let body = "caranguejo é bom".as_bytes().to_vec();
    let request = Request::post(server.url("/echo?at=1%20am"), body.clone())
        .header("Content-Type", "text/plain; charset=utf-8")
        .header("X-Note", "low")
        .header("Cookie", "own=1");
    let response = fetch(send, request).expect("a response");
    assert_eq!((response.status, &response.body), (201, &body));
    let request = &server.received()[0];
    assert_eq!(request.line, "POST /echo?at=1%20am HTTP/1.1");
    assert_eq!(
        request.header("content-type"),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(request.header("x-note"), Some("low"));
    assert_eq!(request.header("cookie"), Some("own=1"));
    assert_eq!(request.body, body);
}

pub fn every_method_is_sent(send: Sender) {
    let server = Server::new();
    let methods = [
        Method::Get,
        Method::Head,
        Method::Post,
        Method::Put,
        Method::Patch,
        Method::Delete,
        Method::Options,
    ];
    for method in methods {
        let request = Request::new(method, server.url("/hello"));
        let has_body = !matches!(method, Method::Get | Method::Head);
        let request = if has_body { request.body("a") } else { request };
        let response = fetch(send, request).expect("a response");
        assert_eq!(response.status, 200, "{method:?}");
        let body = if method == Method::Head {
            &b""[..]
        } else {
            b"tide"
        };
        assert_eq!(response.body, body, "{method:?}");
    }
    let received = server.received();
    let names = received
        .iter()
        .map(|request| request.line.split(' ').next().unwrap_or(""));
    assert!(names.eq(methods.map(Method::name)));
}

pub fn an_error_status_is_a_response(send: Sender) {
    let server = Server::new();
    let response = fetch(send, server.url("/missing").into()).expect("a response");
    assert_eq!((response.status, response.is_ok()), (404, false));
    assert_eq!(response.body, b"nothing here");
}

pub fn a_redirect_is_followed(send: Sender) {
    let server = Server::new();
    let response = fetch(send, server.url("/moved").into()).expect("a response");
    assert_eq!((response.status, &*response.body), (200, &b"tide"[..]));
    assert_eq!(response.url, server.url("/hello"));
}

pub fn a_redirect_makes_a_get_of_a_post_unless_it_says_not_to(send: Sender) {
    let server = Server::new();
    for path in ["/moved", "/moved/as-it-is"] {
        let request = Request::post(server.url(path), "low")
            .header("Content-Type", "text/plain")
            .header("X-Note", "six");
        fetch(send, request).expect("a response");
    }
    let received = server.received();
    let arrived = received.iter().filter(|request| request.path() == "/hello");
    let arrived = arrived.map(|request| {
        assert_eq!(request.header("x-note"), Some("six"));
        let method = request.line.split(' ').next().unwrap_or("");
        (method, request.header("content-type"), &*request.body)
    });
    let expected = [
        ("GET", None, &b""[..]),
        ("POST", Some("text/plain"), &b"low"[..]),
    ];
    assert!(arrived.eq(expected), "{received:?}");
}

pub fn a_redirect_without_an_end_is_an_error(send: Sender) {
    let server = Server::new();
    let result = fetch(send, server.url("/around").into());
    assert!(result.is_err(), "{result:?}");
}

pub fn credentials_do_not_follow_a_redirect_to_another_server(send: Sender) {
    let [server, other] = [Server::new(), Server::new()];
    let ask = |target: &Server| {
        let request = Request::get(server.url(&format!("/moved/to/{}", target.port())))
            .header("Authorization", "Bearer low")
            .header("Cookie", "own=1")
            .header("X-Note", "six");
        fetch(send, request).expect("a response");
        let received = target.received();
        let last = received.last().expect("a request").clone();
        assert_eq!(
            (last.path(), last.header("x-note")),
            ("/hello", Some("six"))
        );
        ["authorization", "cookie"].map(|name| last.header(name).is_some())
    };
    assert_eq!(ask(&server), [true, true]);
    assert_eq!(ask(&other), [false, false]);
}

pub fn a_304_that_repeats_a_length_has_no_body(send: Sender) {
    let server = Server::new();
    let request = Request::get(server.url("/unchanged")).header("If-None-Match", "\"a\"");
    let response = fetch(send, request).expect("a response");
    assert_eq!((response.status, &*response.body), (304, &b""[..]));
    assert_eq!(response.header("Content-Length"), Some("1000000"));
    let next = fetch(send, server.url("/hello").into()).expect("a response");
    assert_eq!(next.body, b"tide");
}

pub fn a_compressed_body_is_decompressed(send: Sender) {
    let server = Server::new();
    let response = fetch(send, server.url("/packed").into()).expect("a response");
    assert_eq!(response.header("Content-Encoding"), Some("gzip"));
    let text = response.text().expect("a text");
    assert_eq!(text, "low tide, high tide, low tide, high tide");
}

pub fn a_compressed_body_cut_short_is_an_error(send: Sender) {
    let server = Server::new();
    let result = fetch(send, server.url("/packed/half").into());
    assert!(result.is_err(), "{result:?}");
}

pub fn a_range_is_requested_without_compression(send: Sender) {
    let server = Server::new();
    let request = Request::get(server.url("/hello")).header("Range", "bytes=0-3");
    fetch(send, request).expect("a response");
    fetch(send, server.url("/hello").into()).expect("a response");
    let received = server.received();
    let accepts_gzip = received.iter().map(|request| {
        let encodings = request.header("accept-encoding").unwrap_or("");
        encodings.contains("gzip")
    });
    assert!(accepts_gzip.eq([false, true]), "{received:?}");
}

pub fn a_large_body_arrives_complete(send: Sender) {
    let server = Server::new();
    let response = fetch(send, server.url("/large").into()).expect("a response");
    assert_eq!(response.body.len(), LARGE);
    assert!(response.body.iter().all(|byte| *byte == 7));
}

pub fn many_requests_run_at_once(send: Sender) {
    let server = Server::new();
    let bodies: Vec<Vec<u8>> = (0..40_u8)
        .map(|at| vec![at; 100 + usize::from(at)])
        .collect();
    let requests: Vec<_> = bodies
        .iter()
        .map(|body| start(send, Request::post(server.url("/echo"), body.clone())))
        .collect();
    for ((_handle, received), body) in requests.iter().zip(&bodies) {
        let result = received.recv_timeout(TIMEOUT).expect("a result");
        assert_eq!(result.expect("a response").body, *body);
    }
}

pub fn requests_for_one_url_do_not_wait_for_each_other(send: Sender) {
    let server = Server::new();
    let requests = [0, 1].map(|_| start(send, server.url("/both").into()));
    for (_handle, received) in &requests {
        let result = received.recv_timeout(TIMEOUT / 2).expect("a result");
        assert_eq!(result.expect("a response").body, b"both");
    }
}

// The body tells how many requests there were. A system may write its cache after it told the response.
pub fn a_cacheable_response_is_not_requested_again(send: Sender) {
    let server = Server::new();
    let fetch_kept = || {
        fetch(send, server.url("/kept").into())
            .expect("a response")
            .body
    };
    let mut last = fetch_kept();
    let is_kept = (0..10).any(|_| {
        std::thread::sleep(Duration::from_millis(300));
        let body = fetch_kept();
        std::mem::replace(&mut last, body.clone()) == body
    });
    assert!(is_kept, "{:?}", server.received());
}

pub fn cookies_are_not_stored(send: Sender) {
    let server = Server::new();
    for _ in 0..2 {
        fetch(send, server.url("/cookie").into()).expect("a response");
    }
    assert!(
        server
            .received()
            .iter()
            .all(|request| request.header("cookie").is_none())
    );
}

pub fn a_slow_response_times_out(send: Sender) {
    let server = Server::new();
    let request = Request::get(server.url("/late")).timeout(Duration::from_secs(1));
    assert_eq!(fetch(send, request), Err(Error::TimedOut));
}

pub fn an_upload_may_take_longer_than_the_time_limit(send: Sender) {
    let server = Server::new();
    let request = Request::post(server.url("/slowly"), vec![7; SLOW_UPLOAD]);
    let response = fetch(send, request.timeout(Duration::from_secs(1)));
    assert_eq!(response.expect("a response").status, 200);
    assert_eq!(server.received()[0].body.len(), SLOW_UPLOAD);
}

pub fn a_missing_server_is_unreachable(send: Sender) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    drop(listener);
    let refused = fetch(send, format!("http://127.0.0.1:{port}/").into());
    assert_eq!(refused, Err(Error::Unreachable));
    let unresolved = fetch(send, "http://nobody.invalid/".into());
    assert_eq!(unresolved, Err(Error::Unreachable));
}

pub fn an_invalid_url_is_rejected(send: Sender) {
    for url in ["", "tide", "http://", "nothing://tide.example/"] {
        let result = fetch(send, url.into());
        assert!(
            matches!(result, Err(Error::InvalidUrl(_))),
            "{url}: {result:?}"
        );
    }
}

pub fn a_dropped_request_is_cancelled(send: Sender) {
    let server = Server::new();
    let (handle, received) = start(send, server.url("/late").into());
    std::thread::sleep(Duration::from_millis(100));
    drop(handle);
    let result = received.recv_timeout(Duration::from_secs(4));
    assert!(result.is_err() || result.is_ok_and(|response| response.is_err()));
}

#[derive(Debug, PartialEq)]
enum Part {
    Head(u16),
    Data(Vec<u8>),
    End(Result<()>),
}

struct Parts(mpsc::Sender<Part>);

impl Receive for Parts {
    fn head(&mut self, response: Response) {
        let _ = self.0.send(Part::Head(response.status));
    }

    fn data(&mut self, bytes: &[u8]) {
        let _ = self.0.send(Part::Data(bytes.to_vec()));
    }

    fn room(&self) -> usize {
        usize::MAX
    }

    fn end(self: Box<Self>, result: Result<()>) {
        let _ = self.0.send(Part::End(result));
    }
}

fn start_in_parts(send: Sender, url: String) -> (RequestHandle, Receiver<Part>) {
    let (sender, parts) = channel();
    let handle = send(url.into(), Box::new(Parts(sender)));
    let next = || parts.recv_timeout(TIMEOUT).expect("a part");
    assert_eq!(next(), Part::Head(200));
    assert_eq!(next(), Part::Data(b"low ".to_vec()));
    (handle, parts)
}

pub fn a_body_is_received_as_it_arrives(send: Sender) {
    let server = Server::new();
    let (_handle, parts) = start_in_parts(send, server.url("/parts"));
    assert_eq!(parts.try_recv(), Err(mpsc::TryRecvError::Empty));
    server.send_the_other_half();
    let next = || parts.recv_timeout(TIMEOUT).expect("a part");
    assert_eq!(next(), Part::Data(b"six".to_vec()));
    assert_eq!(next(), Part::End(Ok(())));
}

pub fn a_connection_lost_halfway_is_an_error(send: Sender) {
    let server = Server::new();
    let (_handle, parts) = start_in_parts(send, server.url("/broken"));
    server.send_the_other_half();
    let end = parts.recv_timeout(TIMEOUT).expect("a part");
    assert!(matches!(end, Part::End(Err(_))), "{end:?}");
}

pub fn a_server_that_hangs_up_was_reached(send: Sender) {
    let server = Server::new();
    let result = fetch(send, Request::post(server.url("/hangs-up"), "low"));
    let error = result.expect_err("there is no answer");
    assert_eq!(server.received()[0].body, b"low");
    assert_ne!(error, Error::Unreachable, "it would be sent again");
}

pub fn a_request_dropped_halfway_receives_no_more(send: Sender) {
    let server = Server::new();
    let (handle, parts) = start_in_parts(send, server.url("/parts"));
    drop(handle);
    std::thread::sleep(Duration::from_millis(100));
    server.send_the_other_half();
    let after = parts.recv_timeout(Duration::from_secs(4));
    let is_over = matches!(
        after,
        Err(RecvTimeoutError::Disconnected) | Ok(Part::End(Err(_)))
    );
    assert!(is_over, "{after:?}");
}
