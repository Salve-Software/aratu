use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

use super::sockets;

pub(super) const LARGE: usize = 3 << 20;
const GZIPPED: [u8; 38] = [
    31, 139, 8, 0, 0, 0, 0, 0, 2, 255, 203, 201, 47, 87, 40, 201, 76, 73, 213, 81, 200, 200, 76,
    207, 128, 50, 115, 48, 5, 1, 139, 58, 234, 242, 40, 0, 0, 0,
];

#[derive(Clone, Debug, Default)]
pub(super) struct ReceivedRequest {
    pub(super) line: String,
    headers: Vec<(String, String)>,
    pub(super) body: Vec<u8>,
}

impl ReceivedRequest {
    pub(super) fn read(stream: &mut BufReader<TcpStream>) -> Option<Self> {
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

    pub(super) fn header(&self, name: &str) -> Option<&str> {
        let mut headers = self.headers.iter();
        headers
            .find(|(own, _)| own == name)
            .map(|(_, value)| &**value)
    }

    pub(super) fn path(&self) -> &str {
        let target = self.line.split(' ').nth(1).unwrap_or("");
        target.split('?').next().unwrap_or("")
    }
}

struct Shared {
    received: Mutex<Vec<ReceivedRequest>>,
    halfway: Barrier,
}

pub(super) struct Server {
    port: u16,
    shared: Arc<Shared>,
}

impl Server {
    pub(super) fn new() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let shared = Arc::new(Shared {
            received: Mutex::default(),
            halfway: Barrier::new(2),
        });
        let served = Arc::clone(&shared);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = Arc::clone(&served);
                std::thread::spawn(move || serve(stream, &shared));
            }
        });
        Self { port, shared }
    }

    pub(super) fn url(&self, path: &str) -> String {
        format!("http://127.0.0.1:{}{path}", self.port)
    }

    pub(super) fn socket_url(&self, path: &str) -> String {
        format!("ws://127.0.0.1:{}{path}", self.port)
    }

    pub(super) fn received(&self) -> Vec<ReceivedRequest> {
        (self.shared.received.lock().expect("a healthy lock")).clone()
    }

    pub(super) fn send_the_other_half(&self) {
        self.shared.halfway.wait();
    }
}

fn serve_in_parts(writer: &mut TcpStream, halfway: &Barrier) -> io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\n\
                Transfer-Encoding: chunked\r\n\r\n";
    writer.write_all(head.as_bytes())?;
    writer.write_all(b"4\r\nlow \r\n")?;
    halfway.wait();
    writer.write_all(b"3\r\nsix\r\n0\r\n\r\n")
}

fn serve_half(writer: &mut TcpStream, halfway: &Barrier) -> io::Result<()> {
    let head = "HTTP/1.1 200 OK\r\nContent-Type: text/event-stream\r\nContent-Length: 7\r\n\r\n";
    writer.write_all(head.as_bytes())?;
    writer.write_all(b"low ")?;
    halfway.wait();
    Ok(())
}

fn serve_packed_half(writer: &mut TcpStream) -> io::Result<()> {
    let length = GZIPPED.len();
    let head =
        format!("HTTP/1.1 200 OK\r\nContent-Encoding: gzip\r\nContent-Length: {length}\r\n\r\n");
    writer.write_all(head.as_bytes())?;
    writer.write_all(&GZIPPED[..length / 2])
}

fn serve_unchanged(writer: &mut TcpStream) -> io::Result<()> {
    writer.write_all(b"HTTP/1.1 304 Not Modified\r\nContent-Length: 1000000\r\n\r\n")
}

fn serve(mut writer: TcpStream, shared: &Shared) -> io::Result<()> {
    static REQUESTS: AtomicU32 = AtomicU32::new(0);
    let mut reader = BufReader::new(writer.try_clone()?);
    while let Some(request) = ReceivedRequest::read(&mut reader) {
        let count = REQUESTS.fetch_add(1, Ordering::Relaxed);
        (shared.received.lock().expect("a healthy lock")).push(request.clone());
        if request.header("upgrade").is_some() {
            return sockets::serve(&request, &mut reader, &mut writer);
        }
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
                return Ok(());
            }
            "/parts" => {
                serve_in_parts(&mut writer, &shared.halfway)?;
                continue;
            }
            "/broken" => return serve_half(&mut writer, &shared.halfway),
            "/packed/half" => return serve_packed_half(&mut writer),
            "/unchanged" => {
                serve_unchanged(&mut writer)?;
                continue;
            }
            _ => ("404 Not Found", String::new(), b"nothing here".to_vec()),
        };
        let length = body.len();
        let head = format!("HTTP/1.1 {status}\r\n{headers}Content-Length: {length}\r\n\r\n");
        writer.write_all(head.as_bytes())?;
        if !request.line.starts_with("HEAD ") {
            writer.write_all(&body)?;
        }
    }
    Ok(())
}
