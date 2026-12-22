//! Worker threads that decode images and report each one as it is done.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use aratu_scene::Image;

use crate::{Error, Size, System, decode};

/// Where encoded bytes come from.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Source {
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    File(PathBuf),
}

/// An image to decode at a size, under the caller's `id`.
#[derive(Clone, Debug)]
pub struct Request {
    pub id: u64,
    pub source: Source,
    pub size: Size,
}

#[derive(Debug)]
pub struct Decoded {
    pub id: u64,
    pub image: Result<Image, Error>,
}

/// Hands requests to a decoder from any thread, for as long as it is there.
#[derive(Clone)]
pub struct Submitter(Arc<Mutex<Option<Sender<Request>>>>);

impl Submitter {
    pub fn submit(&self, request: Request) {
        if let Ok(requests) = self.0.lock()
            && let Some(requests) = &*requests
        {
            let _ = requests.send(request);
        }
    }
}

/// A pool of threads taking requests in order; `done` runs on a worker after each result.
pub struct Decoder {
    requests: Submitter,
    results: Receiver<Decoded>,
    cancelled: Arc<Mutex<HashSet<u64>>>,
    workers: Vec<JoinHandle<()>>,
}

impl Decoder {
    pub fn new(
        threads: usize,
        system: Option<System>,
        done: impl Fn() + Send + Sync + 'static,
    ) -> Self {
        let (requests, queue) = channel::<Request>();
        let (report, results) = channel();
        let queue = Arc::new(Mutex::new(queue));
        let cancelled = Arc::new(Mutex::new(HashSet::new()));
        let done = Arc::new(done);
        let workers = (0..threads.max(1))
            .filter_map(|index| {
                let queue = Arc::clone(&queue);
                let cancelled = Arc::clone(&cancelled);
                let report = report.clone();
                let done = Arc::clone(&done);
                std::thread::Builder::new()
                    .name(format!("aratu-decode-{index}"))
                    .spawn(move || work(&queue, &cancelled, system, &report, &*done))
                    .ok()
            })
            .collect();
        Self {
            requests: Submitter(Arc::new(Mutex::new(Some(requests)))),
            results,
            cancelled,
            workers,
        }
    }

    /// Asks that request `id` be skipped; if a worker took it already, its result is left out.
    pub fn cancel(&self, id: u64) {
        if let Ok(mut cancelled) = self.cancelled.lock() {
            cancelled.insert(id);
        }
    }

    pub fn submit(&self, request: Request) {
        self.requests.submit(request);
    }

    pub fn submitter(&self) -> Submitter {
        self.requests.clone()
    }

    /// The results ready now, without waiting for the others, less the cancelled ones.
    pub fn finished(&self) -> impl Iterator<Item = Decoded> + '_ {
        self.results.try_iter().filter(|decoded| {
            self.cancelled
                .lock()
                .map_or(true, |mut cancelled| !cancelled.remove(&decoded.id))
        })
    }
}

impl Drop for Decoder {
    fn drop(&mut self) {
        if let Ok(mut requests) = self.requests.0.lock() {
            *requests = None;
        }
        for worker in self.workers.drain(..) {
            let _ = worker.join();
        }
    }
}

fn work(
    queue: &Mutex<Receiver<Request>>,
    cancelled: &Mutex<HashSet<u64>>,
    system: Option<System>,
    report: &Sender<Decoded>,
    done: &dyn Fn(),
) {
    loop {
        let next = match queue.lock() {
            Ok(queue) => queue.recv(),
            Err(_) => return,
        };
        let Ok(request) = next else {
            return;
        };
        if cancelled
            .lock()
            .is_ok_and(|mut cancelled| cancelled.remove(&request.id))
        {
            continue;
        }
        let made = |bytes: &[u8]| decode(bytes, request.size, system);
        let image = match &request.source {
            Source::Static(bytes) => made(bytes),
            Source::Bytes(bytes) => made(bytes),
            Source::File(path) => std::fs::read(path)
                .map_err(Error::from)
                .and_then(|bytes| made(&bytes)),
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

#[cfg(test)]
mod tests {
    use super::*;

    const JPEG: &[u8] = include_bytes!("../tests/fixtures/halves.jpg");

    fn request(id: u64) -> Request {
        Request {
            id,
            source: Source::Static(JPEG),
            size: Size::Whole,
        }
    }

    #[test]
    fn a_request_cancelled_before_a_worker_takes_it_is_never_decoded() {
        let (requests, queue) = channel();
        let (report, results) = channel();
        let cancelled = Mutex::new(HashSet::from([2]));
        for id in 1..=3 {
            requests.send(request(id)).expect("the queue is open");
        }
        drop(requests);

        work(&Mutex::new(queue), &cancelled, None, &report, &|| {});

        let ids: Vec<u64> = results.try_iter().map(|decoded| decoded.id).collect();
        assert_eq!(ids, [1, 3]);
        assert!(
            cancelled.lock().expect("unpoisoned").is_empty(),
            "the mark is spent"
        );
    }

    #[test]
    fn a_decoder_that_is_gone_does_not_wait_for_who_may_still_ask() {
        let decoder = Decoder::new(2, None, || {});
        let submitter = decoder.submitter();
        drop(decoder);
        submitter.submit(request(1));
    }

    #[test]
    fn a_result_that_came_back_after_its_cancel_is_left_out() {
        let decoder = Decoder::new(1, None, || {});
        decoder.submit(request(7));
        let mut waited = 0;
        while decoder.results.try_recv().is_err() && waited < 5_000 {
            std::thread::sleep(std::time::Duration::from_millis(1));
            waited += 1;
        }
        decoder.submit(request(8));
        decoder.cancel(8);
        decoder.cancel(9);

        std::thread::sleep(std::time::Duration::from_millis(50));
        let late: Vec<u64> = decoder.finished().map(|decoded| decoded.id).collect();

        assert!(late.is_empty(), "{late:?}");
    }
}
