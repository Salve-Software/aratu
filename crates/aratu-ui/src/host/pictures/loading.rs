//! Asks for images: the decoder for those in files and in memory, and servers for the others.

use aratu_image::{Coverage, Decoder, Form, Frame, Request, Source};
use aratu_scene::{Image, ImageId, Rect, Scene};
use aratu_shell::Waker;

use super::Pictures;
use super::decoded::{DecodedImages, ImageKey, LoadState, Origin, Texels};
use super::downloads::Asked;
use super::shapes::{cover_now, is_quick};
use crate::canvas::Sketch;
use crate::element::media::{ImageSource, ImageState};
use crate::host::{Host, read, with};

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

// Only a screen reads an image where the system shares it.
fn placer_with(waker: Option<&Waker>) -> fn(Image) -> Image {
    if waker.is_some() {
        aratu_shell::share_image
    } else {
        std::convert::identity
    }
}

pub(crate) fn placer() -> fn(Image) -> Image {
    read(|host| placer_with(host.waker.as_ref()))
}

// It comes with what shows an image (ADR-0154).
#[derive(Clone, Copy)]
pub(crate) struct ImageReader {
    make_decoder: fn(Option<&Waker>) -> Decoder,
    pub(super) cover: fn(&ImageSource, &Frame) -> Option<Coverage>,
    pub(super) is_quick: fn(&ImageSource) -> bool,
}

impl ImageReader {
    pub(crate) const NEW: Self = Self {
        make_decoder,
        cover: cover_now,
        is_quick,
    };
}

fn make_decoder(waker: Option<&Waker>) -> Decoder {
    let (waker, place) = (waker.cloned(), placer_with(waker));
    let threads =
        std::thread::available_parallelism().map_or(2, |cores| (cores.get() / 2).clamp(1, 4));
    Decoder::new(threads, aratu_shell::image_decoder(), place, move || {
        if let Some(waker) = &waker {
            waker.wake();
        }
    })
}

impl DecodedImages {
    pub(super) fn read_with(&mut self, reader: Option<ImageReader>) {
        self.reader = reader.or(self.reader);
    }

    fn reader(&self) -> ImageReader {
        self.reader.expect("it came with the image")
    }

    fn decoder(&mut self, waker: Option<&Waker>) -> &Decoder {
        let reader = self.reader();
        self.decoder
            .get_or_insert_with(|| (reader.make_decoder)(waker))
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

    fn asked_for_another_size(&self, origin: &Origin) -> Option<&Asked> {
        let mut same = self.requests.values().filter(|key| key.origin == *origin);
        same.find_map(|key| {
            let asked = self.entries.get(key)?.asked.as_ref();
            asked.filter(|asked| !asked.is_lost())
        })
    }

    fn fetch(&mut self, key: &ImageKey, url: &str, waker: Option<&Waker>) -> Loaded {
        let id = self.track_request(key);
        let decoder = self.decoder(waker).submitter();
        let image = Request {
            id,
            source: Source::Static(&[]),
            form: key.form.clone(),
            shading: key.shading.clone(),
        };
        let under_way = self.asked_for_another_size(&key.origin).map(Asked::too);
        let asked = under_way.unwrap_or_else(|| Asked::new(url, decoder));
        asked.make(image);
        Loaded {
            asked: Some(asked),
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
        let reader = match (&shown.source, &key.form) {
            (ImageSource::Drawing(sketch), _) => {
                let sketch = sketch.clone();
                return self.load_sketch(scene, key, node, &sketch);
            }
            (ImageSource::Pixels(image), Form::Colors(_)) if key.shading.is_none() => {
                return Loaded::given(scene.images.insert(image.clone()));
            }
            _ => self.pictures.decoded.reader(),
        };
        let source = shown.source.clone();
        let is_quick = (reader.is_quick)(&source);
        match (source, &key.form) {
            (source, Form::Coverage(frame)) if is_quick => {
                let covered = (reader.cover)(&source, frame);
                covered.map_or(LoadState::Failed, LoadState::from).into()
            }
            (ImageSource::Pixels(image), Form::Colors(_)) if is_quick => {
                Loaded::given(scene.images.insert(image))
            }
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
