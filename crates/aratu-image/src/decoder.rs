//! Decodes images on worker threads.

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use aratu_scene::Image;

use crate::movement::File;
use crate::{
    Coverage, Error, Frame, LARGEST, Middle, Movement, Shade, Shading, Shot, Size, System, cover,
    decode_up_to,
};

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
    fn of_pixels(image: Image, form: &Form) -> Self {
        match form {
            Form::Colors(_) => Self::Colors(image),
            Form::Middle(middle) => {
                let (image, points) = middle.of_image(image);
                Self::Middle(image, points)
            }
            Form::Coverage(frame) => Self::Coverage(Coverage::of_image(&image, frame)),
        }
    }

    fn of_file(file: &[u8], form: &Form, system: Option<System>) -> Result<(Self, bool), Error> {
        match form {
            Form::Colors(size) => {
                let (image, is_whole) = decode_up_to(LARGEST, file, *size, system)?;
                Ok((Self::Colors(image), is_whole))
            }
            Form::Middle(middle) => {
                let (image, points) = middle.decode(file, system)?;
                Ok((Self::Middle(image, points), false))
            }
            Form::Coverage(frame) => Ok((Self::Coverage(cover(file, frame, system)?), false)),
        }
    }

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
    /// Whether it has all pixels of its file, so that a larger one would have no more.
    pub is_whole: bool,
    /// The shadows that were asked for along with it.
    pub shades: Vec<Shade>,
    /// For an image that moves, how long this frame shows, and the frames after it.
    pub moves: Option<(Duration, Movement)>,
}

enum Job {
    Make(Request),
    GoOn(u64, Movement, Instant),
}

/// Sends requests to a decoder from any thread.
#[derive(Clone)]
pub struct Submitter(Arc<Mutex<Option<Sender<Job>>>>);

impl Submitter {
    pub fn submit(&self, request: Request) {
        self.send(Job::Make(request));
    }

    fn send(&self, job: Job) {
        if let Ok(jobs) = self.0.lock()
            && let Some(jobs) = &*jobs
        {
            let _ = jobs.send(job);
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
        let (requests, queue) = channel::<Job>();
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

    /// Decodes the next frame of an image that moves. `done` runs only if it is due by then, as
    /// nobody waits for it before.
    pub fn go_on(&self, id: u64, movement: Movement, due: Instant) {
        self.requests.send(Job::GoOn(id, movement, due));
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
    queue: &Mutex<Receiver<Job>>,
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
        let is_cancelled = |id: u64| (cancelled.lock()).is_ok_and(|mut ids| ids.remove(&id));
        let (decoded, due) = match next {
            Ok(Job::Make(request)) if is_cancelled(request.id) => continue,
            Ok(Job::Make(request)) => (make(request, system), None),
            Ok(Job::GoOn(id, movement, due)) => (go_on(id, movement), Some(due)),
            Err(_) => return,
        };
        let decoded = Decoded {
            made: decoded.made.map(|made| made.placed(place)),
            ..decoded
        };
        if report.send(decoded).is_err() {
            return;
        }
        if due.is_none_or(|due| Instant::now() >= due) {
            done();
        }
    }
}

fn go_on(id: u64, mut movement: Movement) -> Decoded {
    let (made, moves) = match movement.next() {
        Some(Shot { made, lasts }) => (Ok(made), Some((lasts, movement))),
        None => (Err(Error::Empty), None),
    };
    Decoded {
        id,
        made,
        is_whole: false,
        shades: Vec::new(),
        moves,
    }
}

fn make(request: Request, system: Option<System>) -> Decoded {
    let form = &request.form;
    let read = |file: File| {
        let movement = Movement::open(&file, form, system);
        let first = movement.and_then(|mut movement| Some((movement.next()?, movement)));
        match first {
            Some((Shot { made, lasts }, movement)) => (Ok((made, false)), Some((lasts, movement))),
            None => (Made::of_file((*file).as_ref(), form, system), None),
        }
    };
    let (made, moves) = match request.source {
        Source::Static(bytes) => read(Arc::new(bytes)),
        Source::Bytes(bytes) => read(Arc::new(bytes)),
        Source::File(path) => match std::fs::read(path) {
            Ok(bytes) => read(Arc::new(bytes)),
            Err(error) => (Err(error.into()), None),
        },
        Source::Pixels(image) => (Ok((Made::of_pixels(image, form), false)), None),
    };
    let is_whole = made.as_ref().is_ok_and(|(_, is_whole)| *is_whole);
    let made = made.map(|(made, _)| made);
    let shading = made.as_ref().ok().zip(request.shading);
    let shades = shading.map(|(made, shading)| made.shades(&shading));
    Decoded {
        id: request.id,
        made,
        is_whole,
        shades: shades.unwrap_or_default(),
        moves,
    }
}

#[cfg(test)]
mod tests {
    use std::convert::identity;
    use std::sync::atomic::{AtomicU32, Ordering};

    use super::*;

    const JPEG: &[u8] = include_bytes!("../tests/fixtures/halves.jpg");
    const MOVING: &[u8] = include_bytes!("../tests/fixtures/moving.png");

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
            let job = Job::Make(request(id));
            requests.send(job).expect("the queue is open");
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

    fn next_of(decoder: &Decoder) -> Decoded {
        loop {
            if let Some(decoded) = decoder.finished().next() {
                return decoded;
            }
            std::thread::yield_now();
        }
    }

    #[test]
    fn who_does_not_wait_yet_for_the_next_frame_is_not_woken_by_it() {
        let woken = Arc::new(AtomicU32::new(0));
        let counter = Arc::clone(&woken);
        let decoder = Decoder::new(1, None, identity, move || {
            counter.fetch_add(1, Ordering::SeqCst);
        });
        decoder.submit(Request {
            source: Source::Static(MOVING),
            ..request(1)
        });
        let (lasts, movement) = next_of(&decoder).moves.expect("it moves");
        assert_eq!(lasts.as_millis(), 100);

        let in_a_minute = Instant::now() + Duration::from_mins(1);
        decoder.go_on(2, movement, in_a_minute);
        let second = next_of(&decoder);
        let (lasts, movement) = second.moves.expect("a third one");
        assert_eq!((second.id, lasts.as_millis()), (2, 50));

        decoder.go_on(3, movement, Instant::now());
        assert!(next_of(&decoder).made.is_ok());
        drop(decoder);
        assert_eq!(
            woken.load(Ordering::SeqCst),
            2,
            "by the first and the third"
        );
    }
}
