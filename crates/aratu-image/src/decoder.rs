//! Decodes images on worker threads.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;

use aratu_scene::Image;

use crate::{Coverage, Error, Frame, Middle, Shade, Shading, Size, System, cover, decode};

/// Where an image comes from: encoded, in memory or in a file, or as pixels.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Source {
    Static(&'static [u8]),
    Bytes(Arc<[u8]>),
    File(PathBuf),
    Pixels(Image),
}

/// What to make of an image: its pixels, those in its middle, or how much of each pixel of a box it
/// covers.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub enum Form {
    Colors(Size),
    Middle(Middle),
    Coverage(Frame),
}

/// An image to decode, identified by an `id` that the caller chooses.
#[derive(Clone, Debug)]
pub struct Request {
    pub id: u64,
    pub source: Source,
    pub form: Form,
    pub shading: Option<Arc<Shading>>,
}

/// What was made of an image, in the form that was asked for.
#[derive(Debug)]
pub enum Made {
    Colors(Image),
    /// The pixels in the middle, and how many points they take.
    Middle(Image, [f32; 2]),
    Coverage(Coverage),
}

impl Made {
    fn placed(self, place: fn(Image) -> Image) -> Self {
        match self {
            Self::Colors(image) => Self::Colors(place(image)),
            Self::Middle(image, points) => Self::Middle(place(image), points),
            Self::Coverage(coverage) => Self::Coverage(coverage),
        }
    }

    fn shades(&self, shading: &Shading) -> Vec<Shade> {
        match self {
            Self::Colors(image) => shading.of_image(image, None),
            Self::Middle(image, points) => shading.of_image(image, Some(*points)),
            Self::Coverage(coverage) => shading.of(coverage),
        }
    }
}

#[derive(Debug)]
pub struct Decoded {
    pub id: u64,
    pub made: Result<Made, Error>,
    /// The shadows that were asked for along with it.
    pub shades: Vec<Shade>,
}

/// Sends requests to a decoder from any thread.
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

/// A pool of decoding threads. On a worker, each image goes through `place`, and then `done` runs.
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
        place: fn(Image) -> Image,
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
                    .spawn(move || work(&queue, &cancelled, (system, place), &report, &*done))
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

    /// Cancels a request; a result already in progress is discarded.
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

    /// Returns the results that are ready, without blocking.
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
    (system, place): (Option<System>, fn(Image) -> Image),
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
        let make = |bytes: &[u8]| match &request.form {
            Form::Colors(size) => decode(bytes, *size, system).map(Made::Colors),
            Form::Middle(middle) => {
                let (image, points) = middle.decode(bytes, system)?;
                Ok(Made::Middle(image, points))
            }
            Form::Coverage(frame) => cover(bytes, frame, system).map(Made::Coverage),
        };
        let made = match (request.source, &request.form) {
            (Source::Static(bytes), _) => make(bytes),
            (Source::Bytes(bytes), _) => make(&bytes),
            (Source::File(path), _) => std::fs::read(path)
                .map_err(Error::from)
                .and_then(|bytes| make(&bytes)),
            (Source::Pixels(image), Form::Colors(_)) => Ok(Made::Colors(image)),
            (Source::Pixels(image), Form::Middle(middle)) => {
                let (image, points) = middle.of_image(image);
                Ok(Made::Middle(image, points))
            }
            (Source::Pixels(image), Form::Coverage(frame)) => {
                Ok(Made::Coverage(Coverage::of_image(&image, frame)))
            }
        };
        let shading = made.as_ref().ok().zip(request.shading);
        let shades = shading.map(|(made, shading)| made.shades(&shading));
        let decoded = Decoded {
            id: request.id,
            made: made.map(|made| made.placed(place)),
            shades: shades.unwrap_or_default(),
        };
        if report.send(decoded).is_err() {
            return;
        }
        done();
    }
}

#[cfg(test)]
mod tests {
    use std::convert::identity;

    use super::*;

    const JPEG: &[u8] = include_bytes!("../tests/fixtures/halves.jpg");

    fn request(id: u64) -> Request {
        Request {
            id,
            source: Source::Static(JPEG),
            form: Form::Colors(Size::Whole),
            shading: None,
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

        let how = (None, identity as fn(Image) -> Image);
        work(&Mutex::new(queue), &cancelled, how, &report, &|| {});

        let ids: Vec<u64> = results.try_iter().map(|decoded| decoded.id).collect();
        assert_eq!(ids, [1, 3]);
        assert!(
            cancelled.lock().expect("unpoisoned").is_empty(),
            "the mark is spent"
        );
    }

    #[test]
    fn a_decoder_that_is_gone_does_not_wait_for_who_may_still_ask() {
        let decoder = Decoder::new(2, None, identity, || {});
        let submitter = decoder.submitter();
        drop(decoder);
        submitter.submit(request(1));
    }

    #[test]
    fn a_result_that_came_back_after_its_cancel_is_left_out() {
        let decoder = Decoder::new(1, None, identity, || {});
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
