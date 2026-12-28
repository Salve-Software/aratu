//! One request for each address that images come from, however many sizes are made of its answer.

use std::rc::Rc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use aratu_image::{Request, Source, Submitter};
use aratu_net::{RequestHandle, Response};

enum Stage {
    Awaited(Vec<Request>),
    Here(Arc<[u8]>),
}

struct Answer {
    stage: Mutex<Stage>,
    is_lost: AtomicBool,
    decoder: Submitter,
}

pub(super) struct Asked {
    download: Rc<Download>,
    pub(super) network_changed: bool,
}

struct Download {
    _until_dropped: RequestHandle,
    answer: Arc<Answer>,
}

impl Answer {
    fn stage(&self) -> MutexGuard<'_, Stage> {
        self.stage.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn is_lost(&self) -> bool {
        self.is_lost.load(Ordering::Relaxed)
    }

    fn decode(&self, bytes: &Arc<[u8]>, image: Request) {
        self.decoder.submit(Request {
            source: Source::Bytes(Arc::clone(bytes)),
            ..image
        });
    }

    fn make(&self, image: Request) {
        match &mut *self.stage() {
            Stage::Awaited(images) => images.push(image),
            Stage::Here(bytes) => self.decode(bytes, image),
        }
    }

    fn take(&self, result: aratu_net::Result<Response>) {
        self.is_lost.store(result.is_err(), Ordering::Relaxed);
        let response = result.ok().filter(Response::is_ok);
        let bytes = response.map_or_else(Vec::new, |response| response.body);
        let bytes: Arc<[u8]> = bytes.into();
        let mut stage = self.stage();
        let before = std::mem::replace(&mut *stage, Stage::Here(Arc::clone(&bytes)));
        if let Stage::Awaited(images) = before {
            for image in images {
                self.decode(&bytes, image);
            }
        }
    }
}

impl Asked {
    pub(super) fn is_answered(&self) -> bool {
        matches!(*self.download.answer.stage(), Stage::Here(_))
    }

    pub(super) fn is_lost(&self) -> bool {
        self.download.answer.is_lost()
    }

    pub(super) fn new(url: &str, decoder: Submitter) -> Self {
        let answer = Arc::new(Answer {
            stage: Mutex::new(Stage::Awaited(Vec::new())),
            is_lost: AtomicBool::new(false),
            decoder,
        });
        let told = Arc::clone(&answer);
        let receiver = aratu_net::collect(Box::new(move |result| told.take(result)));
        let request = crate::net::send(aratu_net::Request::get(url), receiver);
        let download = Rc::new(Download {
            _until_dropped: request,
            answer,
        });
        Self {
            download,
            network_changed: false,
        }
    }

    pub(super) fn too(&self) -> Self {
        Self {
            download: Rc::clone(&self.download),
            network_changed: false,
        }
    }

    // The answer may be here already.
    pub(super) fn make(&self, image: Request) {
        self.download.answer.make(image);
    }
}
