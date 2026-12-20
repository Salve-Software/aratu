//! Worker threads that decode images and report each one as it is done.

use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use aratu_scene::Image;

use crate::{Error, decode};

/// Where encoded bytes come from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    File(PathBuf),
}

/// An image to decode, scaled to cover `cover` pixels when given, under the caller's `id`.
#[derive(Clone, Debug)]
pub struct Request {
    pub id: u64,
    pub source: Source,
    pub cover: Option<(u32, u32)>,
}

#[derive(Debug)]
pub struct Decoded {
    pub id: u64,
    pub image: Result<Image, Error>,
}

/// A pool of threads taking requests in the order they came; `done` runs on a worker after each
/// result is ready to be taken with `finished`.
pub struct Decoder {
    requests: Option<Sender<Request>>,
    results: Receiver<Decoded>,
    workers: Vec<JoinHandle<()>>,
}

impl Decoder {
    pub fn new(threads: usize, done: impl Fn() + Send + Sync + 'static) -> Self {
        let (requests, queue) = channel::<Request>();
        let (report, results) = channel();
        let queue = Arc::new(Mutex::new(queue));
        let done = Arc::new(done);
        let workers = (0..threads.max(1))
            .filter_map(|index| {
                let queue = Arc::clone(&queue);
                let report = report.clone();
                let done = Arc::clone(&done);
                std::thread::Builder::new()
                    .name(format!("aratu-decode-{index}"))
                    .spawn(move || work(&queue, &report, &*done))
                    .ok()
            })
            .collect();
        Self {
            requests: Some(requests),
            results,
            workers,
        }
    }

    pub fn submit(&self, request: Request) {
        if let Some(requests) = &self.requests {
            let _ = requests.send(request);
        }
    }

    /// The results ready now, without waiting for the others.
    pub fn finished(&self) -> impl Iterator<Item = Decoded> + '_ {
        self.results.try_iter()
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        self.requests = None;
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

fn work(queue: &Mutex<Receiver<Request>>, report: &Sender<Decoded>, done: &dyn Fn()) {
    loop {
        let next = match queue.lock() {
            Ok(queue) => queue.recv(),
            Err(_) => return,
        };
        let Ok(request) = next else {
            return;
        };
        let image = match &request.source {
            Source::Static(bytes) => decode(bytes, request.cover),
            Source::Bytes(bytes) => decode(bytes, request.cover),
            Source::File(path) => std::fs::read(path)
                .map_err(Error::from)
                .and_then(|bytes| decode(&bytes, request.cover)),
        };
        if report
            .send(Decoded {
                id: request.id,
                image,
            })
            .is_err()
        {
            return;
        }
        done();
    }
}
