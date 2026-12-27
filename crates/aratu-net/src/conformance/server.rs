use std::io::{self, BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Barrier, Mutex};
use std::time::Duration;

use super::{TIMEOUT, sockets};

pub(super) const LARGE: usize = 3 << 20;
pub(super) const HUGE: usize = 32 << 20;
// 64 MB a second, a fast network. `NSURLSession` only stops once it has read all that is there.
const HUGE_PART: usize = 64 << 10;
const HUGE_PACE: Duration = Duration::from_millis(1);
// More than a system keeps for the server until it reads.
pub(super) const SLOW_UPLOAD: usize = 24 << 20;
const SLOW_PART: usize = 2 << 20;
const SLOW_PACE: Duration = Duration::from_millis(150);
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
        let is_slow = request.path() == "/slowly";
        request.body = vec![0; length.unwrap_or(0)];
        for part in request.body.chunks_mut(SLOW_PART) {
            if is_slow {
                std::thread::sleep(SLOW_PACE);
            }
            stream.read_exact(part).ok()?;
        }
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
    stalls: Sender<usize>,
}

pub(super) struct Server {
    port: u16,
    shared: Arc<Shared>,
    stalls: Receiver<usize>,
}

impl Server {
    pub(super) fn new() -> Self {
        let listener = TcpListener::bind(("127.0.0.1", 0)).expect("a port");
        let port = listener.local_addr().expect("its address").port();
        let (sender, stalls) = channel();
        let shared = Arc::new(Shared {
            received: Mutex::default(),
            halfway: Barrier::new(2),
            stalls: sender,
        });
        let served = Arc::clone(&shared);
        std::thread::spawn(move || {
            for stream in listener.incoming().flatten() {
                let shared = Arc::clone(&served);
                std::thread::spawn(move || serve(stream, &shared));
            }
        });
        Self {
            port,
            shared,
            stalls,
        }
    }

    pub(super) fn port(&self) -> u16 {
        self.port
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

    pub(super) fn written_before_a_stall(&self) -> usize {
        self.stalls.recv_timeout(TIMEOUT).expect("a huge body")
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

fn serve_huge(writer: &mut TcpStream, stalls: &Sender<usize>) -> io::Result<()> {
    let head = format!("HTTP/1.1 200 OK\r\nContent-Length: {HUGE}\r\n\r\n");
    writer.write_all(head.as_bytes())?;
    writer.set_write_timeout(Some(Duration::from_millis(500)))?;
    let part = vec![7; HUGE_PART];
    let mut written = 0;
    while written < HUGE {
        std::thread::sleep(HUGE_PACE);
        match writer.write(&part[..part.len().min(HUGE - written)]) {
            Ok(count) => written += count,
            Err(error) if error.kind() == io::ErrorKind::WouldBlock => {
                let _ = stalls.send(written);
            }
            Err(error) => return Err(error),
        }
    }
    let _ = stalls.send(written);
    Ok(())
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
            "/moved/as-it-is" => {
                let headers = "Location: /hello\r\n".into();
                ("307 Temporary Redirect", headers, Vec::new())
            }
            "/around" => ("302 Found", "Location: /around\r\n".into(), Vec::new()),
            "/packed" => (
                "200 OK",
                "Content-Encoding: gzip\r\n".into(),
                GZIPPED.to_vec(),
            ),
            "/large" => ("200 OK", String::new(), vec![7; LARGE]),
            "/slowly" => ("200 OK", String::new(), Vec::new()),
            "/both" => {
                shared.halfway.wait();
                ("200 OK", String::new(), b"both".to_vec())
            }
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
            "/hangs-up" => return Ok(()),
            "/huge" => return serve_huge(&mut writer, &shared.stalls),
            "/packed/half" => return serve_packed_half(&mut writer),
            "/unchanged" => {
                serve_unchanged(&mut writer)?;
                continue;
            }
            path => match path.strip_prefix("/moved/to/") {
                Some(port) => {
                    let headers = format!("Location: http://127.0.0.1:{port}/hello\r\n");
                    ("302 Found", headers, Vec::new())
                }
                None => ("404 Not Found", String::new(), b"nothing here".to_vec()),
            },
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
