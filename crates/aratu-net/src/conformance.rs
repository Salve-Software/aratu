//! Tests that every HTTP sender must pass, run against a local server.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{Error, Method, Request, RequestHandle, Response, Result, Sender};

const TIMEOUT: Duration = Duration::from_secs(20);
const LARGE: usize = 3 << 20;

type Case = (&'static str, fn(Sender));

#[macro_export]
macro_rules! sender_tests {
    ($send:path) => {
        $crate::sender_tests!(@cases $send;
            a_response_has_its_status_headers_and_body
            the_server_receives_the_request_as_written
            every_method_is_sent
            an_error_status_is_a_response
            a_redirect_is_followed
            a_compressed_body_is_decompressed
            a_large_body_arrives_complete
            many_requests_run_at_once
            a_cacheable_response_is_not_requested_again
            cookies_are_not_stored
            a_slow_response_times_out
            a_missing_server_is_unreachable
            an_invalid_url_is_rejected
            a_dropped_request_is_cancelled
        );
    };
    (@cases $send:path; $($case:ident)*) => {
        $(
            #[test]
            fn $case() {
                $crate::conformance::$case($send);
            }
        )*
    };
}

/// Runs every case in order and panics on the first failure.
pub fn run_all(send: Sender, mut on_passed: impl FnMut(&str)) {
    let cases: [Case; 14] = [
        ("response parts", a_response_has_its_status_headers_and_body),
        (
            "request as written",
            the_server_receives_the_request_as_written,
        ),
        ("every method", every_method_is_sent),
        ("error status", an_error_status_is_a_response),
        ("redirects", a_redirect_is_followed),
        ("compressed body", a_compressed_body_is_decompressed),
        ("large body", a_large_body_arrives_complete),
        ("many at once", many_requests_run_at_once),
        ("cache", a_cacheable_response_is_not_requested_again),
        ("no cookies", cookies_are_not_stored),
        ("timeout", a_slow_response_times_out),
        ("unreachable server", a_missing_server_is_unreachable),
        ("invalid URL", an_invalid_url_is_rejected),
        ("cancelled request", a_dropped_request_is_cancelled),
    ];
    for (name, case) in cases {
        case(send);
        on_passed(name);
    }
}

const GZIPPED: [u8; 38] = [
    31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 203, 201, 47, 87, 40, 201, 76, 73, 213, 81, 200, 200, 76,
    207, 128, 50, 115, 48, 5, 1, 139, 58, 234, 242, 40, 0, 0, 0,
];

#[derive(Clone, Debug, Default)]
struct ReceivedRequest {
    line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl ReceivedRequest {
    fn read(stream: &mut BufReader<TcpStream>) -> Option<Self> {
        let mut request = Self::default();
        stream
            .read_line(&mut request.line)
            .ok()
            .filter(|read| *read > 0)?;
        request.line.truncate(request.line.trim_end().len());
        loop {
            let mut line = String::new();
            stream.read_line(&mut line).ok().filter(|read| *read > 0)?;
            let Some((name, value)) = line.trim_end().split_once(": ") else {
                break;
            };
            request
                .headers
                .push((name.to_lowercase(), value.to_owned()));
        }
        let length = request
            .header("content-length")
            .and_then(|length| length.parse().ok());
        request.body = vec![0; length.unwrap_or(0)];
        stream.read_exact(&mut request.body).ok()?;
        Some(request)
    }

    fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        headers
            .find(|(own, _)| own == name)
            .map(|(_, value)| &**value)
    }

    fn path(&self) -> &str {
        let target = self.line.split(' ').nth(1).unwrap_or("");
        target.split('?').next().unwrap_or("")
    }
}

struct Server {
    port: u16,
    received: Arc<Mutex<Vec<ReceivedRequest>>>,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let received = Arc::new(Mutex::new(Vec::new()));
        let log = Arc::clone(&received);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let log = Arc::clone(&log);
                std::thread::spawn(move || serve(stream, &log));
            }
        });
        Self { port, received }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn received(&self) -> Vec<ReceivedRequest> {
        self.received.lock().expect("a healthy lock").clone()
    }
}

fn serve(stream: TcpStream, log: &Mutex<Vec<ReceivedRequest>>) {
    static REQUESTS: AtomicU32 = AtomicU32::new(0);
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    while let Some(request) = ReceivedRequest::read(&mut reader) {
        let count = REQUESTS.fetch_add(1, Ordering::Relaxed);
        let (status, headers, body) = match request.path() {
            "/hello" => (
                "200 OK",
                "X-Tide: low\r\nETag: \"a\"\r\n".into(),
                b"tide".to_vec(),
            ),
            "/echo" => ("201 Created", String::new(), request.body.clone()),
            "/moved" => ("302 Found", "Location: /hello\r\n".into(), Vec::new()),
            "/packed" => (
                "200 OK",
                "Content-Encoding: gzip\r\n".into(),
                GZIPPED.to_vec(),
            ),
            "/large" => ("200 OK", String::new(), vec![7; LARGE]),
            "/kept" => {
                let headers = "Cache-Control: public, max-age=600\r\n".into();
                ("200 OK", headers, count.to_string().into_bytes())
            }
            "/cookie" => (
                "200 OK",
                "Set-Cookie: tide=low; Path=/\r\n".into(),
                Vec::new(),
            ),
            "/late" => {
                std::thread::sleep(Duration::from_secs(8));
                return;
            }
            _ => ("404 Not Found", String::new(), b"nothing here".to_vec()),
        };
        let is_head = request.line.starts_with("HEAD ");
        log.lock().expect("a healthy lock").push(request);
        let length = body.len();
        let head = format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\n\r\n");
        let body = if is_head { &[][..] } else { &body };
        if writer
            .write_all(head.as_bytes())
            .and_then(|()| writer.write_all(body))
            .is_err()
        {
            return;
        }
    }
}

fn start(send: Sender, request: Request) -> (RequestHandle, Receiver<Result<Response>>) {
    let (results, received) = channel();
    let callback = move |result| drop(results.send(result));
    let handle = send(request, Box::new(callback));
    (handle, received)
}

fn fetch(send: Sender, request: Request) -> Result<Response> {
    let (_handle, received) = start(send, request);
    received.recv_timeout(TIMEOUT).expect("a result")
}

pub fn a_response_has_its_status_headers_and_body(send: Sender) {
    let server = Server::new();
    let response = fetch(send, server.url("/hello").into()).expect("a response");
    assert_eq!((response.status, response.is_ok()), (200, true));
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
}

pub fn a_compressed_body_is_decompressed(send: Sender) {
    let server = Server::new();
    let response = fetch(send, server.url("/packed").into()).expect("a response");
    let text = response.text().expect("a text");
    assert_eq!(text, "low tide, high tide, low tide, high tide");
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

pub fn a_cacheable_response_is_not_requested_again(send: Sender) {
    let server = Server::new();
    let first = fetch(send, server.url("/kept").into()).expect("a response");
    std::thread::sleep(Duration::from_millis(300));
    let again = fetch(send, server.url("/kept").into()).expect("a response");
    assert_eq!(again.body, first.body);
    assert_eq!(server.received().len(), 1);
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
