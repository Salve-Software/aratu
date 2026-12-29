//! A server of a test, which is not always there, and a folder for what comes from it.

use std::fs;
use std::io::{BufRead, BufReader, Write};
use std::net::{SocketAddr, TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, channel};
use std::thread;
use std::time::Duration;

// What has just come is lost with its connection.
const UNTIL_THE_SYSTEM_TELLS: Duration = Duration::from_millis(100);

pub(crate) fn film(length: usize) -> Vec<u8> {
    (0..length).map(|at| (at / 251 + at) as u8).collect()
}

#[derive(Default)]
pub(crate) struct Head {
    pub(crate) line: String,
    pub(crate) start: Option<usize>,
    pub(crate) length: usize,
}

fn read_head(stream: &mut BufReader<TcpStream>) -> Head {
    let mut head = Head::default();
    let _ = stream.read_line(&mut head.line);
    let mut line = String::new();
    while stream.read_line(&mut line).is_ok_and(|count| count > 2) {
        let (name, value) = line.split_once(':').unwrap_or((&line, ""));
        let value = value.trim();
        match name.to_ascii_lowercase().as_str() {
            "range" => {
                let start = value
                    .strip_prefix("bytes=")
                    .and_then(|range| range.strip_suffix('-'));
                head.start = start.and_then(|start| start.parse().ok());
            }
            "content-length" => head.length = value.parse().unwrap_or(0),
            _ => {}
        }
        line.clear();
    }
    head
}

pub(crate) struct Server {
    pub(crate) address: SocketAddr,
    asked: Receiver<String>,
    pub(crate) most_at_once: Arc<AtomicUsize>,
}

pub(crate) type Answer = fn(usize, &Head, &mut BufReader<TcpStream>);

impl Server {
    pub(crate) fn new(answer: Answer) -> Self {
        let listener = TcpListener::bind("127.0.0.1:0").expect("a port");
        let address = listener.local_addr().expect("an address");
        let (sender, asked) = channel();
        let at_once = Arc::new(AtomicUsize::new(0));
        let most_at_once = Arc::new(AtomicUsize::new(0));
        let most = Arc::clone(&most_at_once);
        thread::spawn(move || {
            for (number, stream) in listener.incoming().flatten().enumerate() {
                let (sender, at_once, most) =
                    (sender.clone(), Arc::clone(&at_once), Arc::clone(&most));
                thread::spawn(move || {
                    let now = at_once.fetch_add(1, Ordering::SeqCst) + 1;
                    most.fetch_max(now, Ordering::SeqCst);
                    let mut stream = BufReader::new(stream);
                    let head = read_head(&mut stream);
                    let start = head.start.map_or(String::new(), |start| start.to_string());
                    let _ = sender.send(start);
                    answer(number, &head, &mut stream);
                    at_once.fetch_sub(1, Ordering::SeqCst);
                });
            }
        });
        Self {
            address,
            asked,
            most_at_once,
        }
    }

    pub(crate) fn asked(&self) -> Vec<String> {
        self.asked.try_iter().collect()
    }
}

pub(crate) fn send_film(length: usize, most: usize, head: &Head, out: &mut BufReader<TcpStream>) {
    let film = film(length);
    let start = head.start.unwrap_or(0);
    let status = if head.start.is_some() {
        format!(
            "206 Part\r\nContent-Range: bytes {start}-{}/{length}",
            length - 1
        )
    } else {
        "200 OK".into()
    };
    let rest = &film[start..];
    let head = format!(
        "HTTP/1.1 {status}\r\nETag: \"7\"\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
        rest.len()
    );
    let out = out.get_mut();
    let _ = out.write_all(head.as_bytes());
    let _ = out.write_all(&rest[..rest.len().min(most)]);
    if most < rest.len() {
        thread::sleep(UNTIL_THE_SYSTEM_TELLS);
    }
}

pub(crate) fn folder(name: &str) -> PathBuf {
    let folder = std::env::temp_dir().join(format!("aratu-{name}-{}", std::process::id()));
    fs::create_dir_all(&folder).expect("a folder");
    folder
}
