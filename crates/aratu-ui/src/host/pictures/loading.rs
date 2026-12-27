//! Asks for images: the decoder for those in files and in memory, and servers for the others.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aratu_image::{Decoder, Form, Request, Source};
use aratu_net::{RequestHandle, Response};
use aratu_scene::{ImageId, Rect, Scene};
use aratu_shell::Waker;

use super::Pictures;
use super::decoded::{DecodedImages, ImageKey, LoadState, Origin, Texels};
use super::shapes::{cover_now, is_quick};
use crate::canvas::Sketch;
use crate::element::media::{ImageSource, ImageState};
use crate::host::{Host, with};

pub(super) struct Asked {
    _until_dropped: RequestHandle,
    answer: Arc<Answer>,
    pub(super) network_changed: bool,
}

#[derive(Default)]
struct Answer {
    is_here: AtomicBool,
    is_lost: AtomicBool,
}

impl Asked {
    pub(super) fn is_answered(&self) -> bool {
        self.answer.is_here.load(Ordering::Relaxed)
    }

    pub(super) fn is_lost(&self) -> bool {
        self.answer.is_lost.load(Ordering::Relaxed)
    }
}

pub(super) struct Loaded {
    pub(super) state: LoadState,
    pub(super) part: Option<Rect>,
    pub(super) asked: Option<Asked>,
    pub(super) is_made_here: bool,
}

impl From<LoadState> for Loaded {
    fn from(state: LoadState) -> Self {
        Self {
            state,
            part: None,
            asked: None,
            is_made_here: true,
        }
    }
}

impl Loaded {
    fn given(image: ImageId) -> Self {
        Self {
            is_made_here: false,
            ..LoadState::Ready(Texels::Image(image)).into()
        }
    }
}

impl DecodedImages {
    fn decoder(&mut self, waker: Option<&Waker>) -> &Decoder {
        self.decoder.get_or_insert_with(|| {
            let (waker, place) = match waker {
                Some(waker) => (Some(waker.clone()), aratu_shell::share_image as fn(_) -> _),
                None => (None, std::convert::identity as fn(_) -> _),
            };
            let threads = std::thread::available_parallelism()
                .map_or(2, |cores| (cores.get() / 2).clamp(1, 4));
            Decoder::new(threads, aratu_shell::image_decoder(), place, move || {
                if let Some(waker) = &waker {
                    waker.wake();
                }
            })
        })
    }

    fn track_request(&mut self, key: &ImageKey) -> u64 {
        let id = self.next_request;
        self.next_request += 1;
        self.requests.insert(id, key.clone());
        id
    }

    pub(super) fn ask(
        &mut self,
        key: &ImageKey,
        source: ImageSource,
        waker: Option<&Waker>,
    ) -> Loaded {
        let is_made_here = !matches!(source, ImageSource::Pixels(_));
        let source = match source {
            ImageSource::Static(bytes) => Source::Static(bytes),
            ImageSource::Bytes(bytes) => Source::Bytes(bytes),
            ImageSource::File(path) => Source::File(path),
            ImageSource::Pixels(image) => Source::Pixels(image),
            ImageSource::Url(url) => return self.fetch(key, &url, waker),
            ImageSource::System(..) | ImageSource::Drawing(_) => return LoadState::Failed.into(),
        };
        let id = self.track_request(key);
        self.decoder(waker).submit(Request {
            id,
            source,
            form: key.form.clone(),
            shading: key.shading.clone(),
        });
        Loaded {
            is_made_here,
            ..LoadState::Decoding(id).into()
        }
    }

    fn fetch(&mut self, key: &ImageKey, url: &str, waker: Option<&Waker>) -> Loaded {
        let id = self.track_request(key);
        let decoder = self.decoder(waker).submitter();
        let (form, shading) = (key.form.clone(), key.shading.clone());
        let answer = Arc::new(Answer::default());
        let told = Arc::clone(&answer);
        let callback = move |result: aratu_net::Result<Response>| {
            told.is_lost.store(result.is_err(), Ordering::Relaxed);
            let response = result.ok().filter(Response::is_ok);
            let bytes = response.map_or_else(Vec::new, |response| response.body);
            decoder.submit(Request {
                id,
                source: Source::Bytes(bytes.into()),
                form,
                shading,
            });
            told.is_here.store(true, Ordering::Relaxed);
        };
        let receiver = aratu_net::collect(Box::new(callback));
        let request = crate::net::send(aratu_net::Request::get(url), receiver);
        Loaded {
            asked: Some(Asked {
                _until_dropped: request,
                answer,
                network_changed: false,
            }),
            ..LoadState::Decoding(id).into()
        }
    }

    pub(super) fn fetch_again(&mut self, key: &ImageKey, waker: Option<&Waker>) {
        let Origin::Url(url) = &key.origin else {
            return;
        };
        let Loaded { state, asked, .. } = self.fetch(key, url, waker);
        if let Some(entry) = self.entries.get_mut(key) {
            (entry.state, entry.asked) = (state, asked);
        }
    }

    fn lost(&self) -> Vec<ImageKey> {
        let entries = self.entries.iter();
        let lost = entries.filter(|(_, entry)| matches!(entry.state, LoadState::Lost));
        lost.map(|(key, _)| key.clone()).collect()
    }
}

pub(crate) fn load_lost_images() {
    with(|host| {
        let Pictures {
            decoded, changed, ..
        } = &mut host.pictures;
        let asked = decoded.entries.values_mut();
        for asked in asked.filter_map(|entry| entry.asked.as_mut()) {
            asked.network_changed = true;
        }
        for key in decoded.lost() {
            decoded.fetch_again(&key, host.waker.as_ref());
            changed.extend(decoded.who_waits_for(&key));
        }
    });
}

impl Host {
    pub(super) fn load_again(&mut self, scene: &mut Scene, node: usize) {
        let index = self.pictures.of_node.get(node);
        let shown = index.and_then(|at| self.pictures.shown[at].as_ref());
        let Some(key) = shown.and_then(|shown| shown.key.clone()) else {
            return;
        };
        if self.pictures.decoded.state_of(&key) != ImageState::Failed {
            return;
        }
        let Loaded { state, asked, .. } = self.load(scene, &key, node);
        if let Some(entry) = self.pictures.decoded.entries.get_mut(&key) {
            (entry.state, entry.asked) = (state, asked);
        }
    }

    pub(super) fn load(&mut self, scene: &mut Scene, key: &ImageKey, node: usize) -> Loaded {
        let index = self.pictures.of_node.get(node).expect("a shown image");
        let shown = self.pictures.shown[index].as_ref().expect("a shown image");
        let source = shown.source.clone();
        let is_quick = is_quick(&source);
        match (source, &key.form) {
            (source, Form::Coverage(frame)) if is_quick => {
                let covered = cover_now(&source, frame);
                covered.map_or(LoadState::Failed, LoadState::from).into()
            }
            (ImageSource::Pixels(image), Form::Colors(_)) if is_quick || key.shading.is_none() => {
                Loaded::given(scene.images.insert(image))
            }
            (ImageSource::Drawing(sketch), _) => self.load_sketch(scene, key, node, &sketch),
            (source, _) => {
                let waker = self.waker.clone();
                self.pictures.decoded.ask(key, source, waker.as_ref())
            }
        }
    }

    fn load_sketch(
        &mut self,
        scene: &mut Scene,
        key: &ImageKey,
        node: usize,
        sketch: &Sketch,
    ) -> Loaded {
        let painted = match key.origin {
            Origin::Canvas(_, scale) => {
                self.paint_sketch(scene, node, sketch, f32::from_bits(scale))
            }
            _ => None,
        };
        painted.map_or(LoadState::Failed.into(), |(image, part)| Loaded {
            part: Some(part),
            ..Loaded::given(image)
        })
    }
}
