//! What whoever sends requests has to do, checked against a server of our own on this device.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use crate::{Answer, Error, Method, Request, Sender, Sent};

/// How long an answer that is meant to come is waited for.
const PATIENCE: Duration = Duration::from_secs(20);
const LARGE: usize = 3 << 20;

/// What a sender has to do, in a few words, and what checks it.
type Case = (&'static str, fn(Sender));

/// Declares a `#[test]` for each thing a sender has to do.
#[macro_export]
macro_rules! sender_tests {
    ($send:path) => {
        $crate::sender_tests!(@cases $send;
            an_answer_has_its_status_its_headers_and_its_body
            a_request_goes_as_it_was_written
            every_method_is_sent
            a_status_that_says_no_is_an_answer
            a_redirect_is_followed
            a_body_comes_unpacked
            a_large_body_comes_whole
            many_requests_go_at_once
            what_may_be_kept_is_not_asked_for_again
            no_cookie_is_kept
            what_does_not_come_in_time_is_given_up
            a_server_that_is_not_there_is_not_reached
            an_address_that_is_none_is_refused
            what_is_let_go_of_is_not_waited_for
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

/// Runs every case one after another, for where tests cannot be told apart; panics as one fails.
pub fn all(send: Sender, mut tell: impl FnMut(&str)) {
    let cases: [Case; 14] = [
        (
            "an answer has its parts",
            an_answer_has_its_status_its_headers_and_its_body,
        ),
        ("as written", a_request_goes_as_it_was_written),
        ("every method", every_method_is_sent),
        ("a no is an answer", a_status_that_says_no_is_an_answer),
        ("redirects", a_redirect_is_followed),
        ("unpacked", a_body_comes_unpacked),
        ("large bodies", a_large_body_comes_whole),
        ("many at once", many_requests_go_at_once),
        ("kept", what_may_be_kept_is_not_asked_for_again),
        ("no cookies", no_cookie_is_kept),
        ("in time", what_does_not_come_in_time_is_given_up),
        ("not there", a_server_that_is_not_there_is_not_reached),
        ("no address", an_address_that_is_none_is_refused),
        ("let go of", what_is_let_go_of_is_not_waited_for),
    ];
    for (name, case) in cases {
        case(send);
        tell(name);
    }
}

/// `low tide, high tide, low tide, high tide`, packed.
const PACKED: [u8; 38] = [
    31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 203, 201, 47, 87, 40, 201, 76, 73, 213, 81, 200, 200, 76,
    207, 128, 50, 115, 48, 5, 1, 139, 58, 234, 242, 40, 0, 0, 0,
];

/// A request as the server got it.
#[derive(Clone, Debug, Default)]
struct Got {
    line: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Got {
    fn read(stream: &mut BufReader<TcpStream>) -> Option<Self> {
        let mut got = Self::default();
        stream
            .read_line(&mut got.line)
            .ok()
            .filter(|read| *read > 0)?;
        got.line.truncate(got.line.trim_end().len());
        loop {
            let mut line = String::new();
            stream.read_line(&mut line).ok().filter(|read| *read > 0)?;
            let Some((name, value)) = line.trim_end().split_once(": ") else {
                break;
            };
            got.headers.push((name.to_lowercase(), value.to_owned()));
        }
        let length = got
            .header("content-length")
            .and_then(|length| length.parse().ok());
        got.body = vec![0; length.unwrap_or(0)];
        stream.read_exact(&mut got.body).ok()?;
        Some(got)
    }

    fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        headers
            .find(|(own, _)| own == name)
            .map(|(_, value)| &**value)
    }

    fn path(&self) -> &str {
        let asked = self.line.split(' ').nth(1).unwrap_or("");
        asked.split('?').next().unwrap_or("")
    }
}

/// A server on a port of its own, and all that it was asked.
struct Server {
    port: u16,
    got: Arc<Mutex<Vec<Got>>>,
}

impl Server {
    fn new() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let got = Arc::new(Mutex::new(Vec::new()));
        let all = Arc::clone(&got);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let all = Arc::clone(&all);
                std::thread::spawn(move || serve(stream, &all));
            }
        });
        Self { port, got }
    }

    fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    fn got(&self) -> Vec<Got> {
        self.got.lock().expect("nobody failed").clone()
    }
}

/// Answers what comes over a connection, until it ends.
fn serve(stream: TcpStream, all: &Mutex<Vec<Got>>) {
    static ASKED: AtomicU32 = AtomicU32::new(0);
    let Ok(mut writer) = stream.try_clone() else {
        return;
    };
    let mut reader = BufReader::new(stream);
    while let Some(got) = Got::read(&mut reader) {
        let count = ASKED.fetch_add(1, Ordering::Relaxed);
        let (status, headers, body) = match got.path() {
            "/hello" => (
                "200 OK",
                "X-Tide: low\r\nETag: \"a\"\r\n".into(),
                b"tide".to_vec(),
            ),
            "/echo" => ("201 Created", String::new(), got.body.clone()),
            "/moved" => ("302 Found", "Location: /hello\r\n".into(), Vec::new()),
            "/packed" => (
                "200 OK",
                "Content-Encoding: gzip\r\n".into(),
                PACKED.to_vec(),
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
        let is_head = got.line.starts_with("HEAD ");
        all.lock().expect("nobody failed").push(got);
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

fn sent(send: Sender, request: Request) -> (Sent, Receiver<Answer>) {
    let (told, heard) = channel();
    let sent = send(request, Box::new(move |answer| drop(told.send(answer))));
    (sent, heard)
}

fn ask(send: Sender, request: Request) -> Answer {
    let (_sent, heard) = sent(send, request);
    heard
        .recv_timeout(PATIENCE)
        .expect("an answer, whatever it says")
}

pub fn an_answer_has_its_status_its_headers_and_its_body(send: Sender) {
    let server = Server::new();
    let answer = ask(send, server.url("/hello").into()).expect("an answer");
    assert_eq!((answer.status, answer.is_ok()), (200, true));
    assert_eq!(answer.header("x-tide"), Some("low"));
    assert_eq!(answer.header("ETag"), Some("\"a\""));
    assert_eq!(answer.text().as_deref(), Ok("tide"));
}

pub fn a_request_goes_as_it_was_written(send: Sender) {
    let server = Server::new();
    let body = "caranguejo é bom".as_bytes().to_vec();
    let request = Request::post(server.url("/echo?at=1%20am"), body.clone())
        .header("Content-Type", "text/plain; charset=utf-8")
        .header("X-Note", "low")
        .header("Cookie", "own=1");
    let answer = ask(send, request).expect("an answer");
    assert_eq!((answer.status, &answer.body), (201, &body));
    let got = &server.got()[0];
    assert_eq!(got.line, "POST /echo?at=1%20am HTTP/1.1");
    assert_eq!(
        got.header("content-type"),
        Some("text/plain; charset=utf-8")
    );
    assert_eq!(got.header("x-note"), Some("low"));
    assert_eq!(got.header("cookie"), Some("own=1"));
    assert_eq!(got.body, body);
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
        let answer = ask(send, request).expect("an answer");
        assert_eq!(answer.status, 200, "{method:?}");
        let body = if method == Method::Head {
            &b""[..]
        } else {
            b"tide"
        };
        assert_eq!(answer.body, body, "{method:?}");
    }
    let got = server.got();
    let lines = got
        .iter()
        .map(|got| got.line.split(' ').next().unwrap_or(""));
    assert!(lines.eq(methods.map(Method::name)));
}

pub fn a_status_that_says_no_is_an_answer(send: Sender) {
    let server = Server::new();
    let answer = ask(send, server.url("/missing").into()).expect("an answer");
    assert_eq!((answer.status, answer.is_ok()), (404, false));
    assert_eq!(answer.body, b"nothing here");
}

pub fn a_redirect_is_followed(send: Sender) {
    let server = Server::new();
    let answer = ask(send, server.url("/moved").into()).expect("an answer");
    assert_eq!((answer.status, &*answer.body), (200, &b"tide"[..]));
}

pub fn a_body_comes_unpacked(send: Sender) {
    let server = Server::new();
    let answer = ask(send, server.url("/packed").into()).expect("an answer");
    let text = answer.text().expect("a text");
    assert_eq!(text, "low tide, high tide, low tide, high tide");
}

pub fn a_large_body_comes_whole(send: Sender) {
    let server = Server::new();
    let answer = ask(send, server.url("/large").into()).expect("an answer");
    assert_eq!(answer.body.len(), LARGE);
    assert!(answer.body.iter().all(|byte| *byte == 7));
}

pub fn many_requests_go_at_once(send: Sender) {
    let server = Server::new();
    let bodies: Vec<Vec<u8>> = (0..40_u8)
        .map(|at| vec![at; 100 + usize::from(at)])
        .collect();
    let asked: Vec<_> = bodies
        .iter()
        .map(|body| sent(send, Request::post(server.url("/echo"), body.clone())))
        .collect();
    for ((_sent, heard), body) in asked.iter().zip(&bodies) {
        let answer = heard.recv_timeout(PATIENCE).expect("an answer");
        assert_eq!(answer.expect("an answer").body, *body, "each its own");
    }
}

pub fn what_may_be_kept_is_not_asked_for_again(send: Sender) {
    let server = Server::new();
    let first = ask(send, server.url("/kept").into()).expect("an answer");
    std::thread::sleep(Duration::from_millis(300));
    let again = ask(send, server.url("/kept").into()).expect("an answer");
    assert_eq!(again.body, first.body);
    assert_eq!(server.got().len(), 1);
}

pub fn no_cookie_is_kept(send: Sender) {
    let server = Server::new();
    for _ in 0..2 {
        ask(send, server.url("/cookie").into()).expect("an answer");
    }
    assert!(
        server
            .got()
            .iter()
            .all(|got| got.header("cookie").is_none())
    );
}

pub fn what_does_not_come_in_time_is_given_up(send: Sender) {
    let server = Server::new();
    let request = Request::get(server.url("/late")).timeout(Duration::from_secs(1));
    assert_eq!(ask(send, request), Err(Error::TimedOut));
}

pub fn a_server_that_is_not_there_is_not_reached(send: Sender) {
    let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
    let port = listener.local_addr().expect("its address").port();
    drop(listener);
    let nobody = ask(send, format!("http://127.0.0.1:{port}/").into());
    assert_eq!(nobody, Err(Error::Unreachable));
    let nowhere = ask(send, "http://nobody.invalid/".into());
    assert_eq!(nowhere, Err(Error::Unreachable));
}

pub fn an_address_that_is_none_is_refused(send: Sender) {
    for address in ["", "tide", "http://", "nothing://tide.example/"] {
        let answer = ask(send, address.into());
        assert!(
            matches!(answer, Err(Error::Address(_))),
            "{address}: {answer:?}"
        );
    }
}

pub fn what_is_let_go_of_is_not_waited_for(send: Sender) {
    let server = Server::new();
    let (sent, heard) = sent(send, server.url("/late").into());
    std::thread::sleep(Duration::from_millis(100));
    drop(sent);
    let answer = heard.recv_timeout(Duration::from_secs(4));
    assert!(answer.is_err() || answer.is_ok_and(|answer| answer.is_err()));
}
