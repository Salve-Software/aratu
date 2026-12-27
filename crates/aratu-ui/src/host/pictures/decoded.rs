//! The images that elements show, decoded once for each size that they are shown at, and kept for a
//! while after the last of those elements left.

use std::mem::discriminant;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use aratu_image::{
    Coverage, Decoder, Fit, Form, Made, Middle, Request, Shade, Shading, Size, Source,
};
use aratu_net::{RequestHandle, Response};
use aratu_scene::{Image, ImageId, Radii, Rect, Scene};
use aratu_shell::Waker;
use aratu_text::Weight;
use rustc_hash::FxHashMap;

use super::ShownImage;
use super::shapes::{Shape, cover_now, is_quick};
use super::shelves::{MOST_KEPT, Place, Shelves};
use crate::element::media::{ImageSource, ImageState};
use crate::host::sketches::scale_in;
use crate::host::{Host, read};

const SIZE_STEP: u32 = 16;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Origin {
    Memory(usize, usize),
    File(PathBuf),
    Url(Arc<str>),
    System(Arc<str>, Weight),
    Canvas(u64, u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ImageKey {
    origin: Origin,
    form: Form,
    shading: Option<Arc<Shading>>,
}

#[derive(Clone)]
pub(super) enum Texels {
    Image(ImageId),
    Shape(Rc<Shape>),
}

enum LoadState {
    Decoding(u64),
    Ready(Texels),
    Failed,
}

struct Loaded {
    state: LoadState,
    part: Option<Rect>,
    asked: Option<Asked>,
    is_made_here: bool,
}

// The request, which ends with it, and whether it was answered.
type Asked = (RequestHandle, Arc<AtomicBool>);

struct CachedImage {
    state: LoadState,
    part: Option<Rect>,
    points: Option<[f32; 2]>,
    shades: Vec<Rc<Shade>>,
    asked: Option<Asked>,
    is_made_here: bool,
    place: Option<Place>,
    users: usize,
    waiting: Vec<usize>,
}

#[derive(Default)]
pub(super) struct DecodedImages {
    entries: FxHashMap<ImageKey, CachedImage>,
    requests: FxHashMap<u64, ImageKey>,
    next_request: u64,
    shelves: Shelves,
    decoder: Option<Decoder>,
}

fn colors_of(shown: &ShownImage, frame: Rect) -> Form {
    let pixels = |length: f32| {
        let least = (length * shown.density).ceil() as u32;
        least.next_multiple_of(SIZE_STEP).max(1)
    };
    let (across, down) = (pixels(frame.w), pixels(frame.h));
    Form::Colors(match (&shown.source, shown.fit) {
        (ImageSource::Pixels(_) | ImageSource::Drawing(_), _) => Size::Whole,
        (_, Fit::Contain) => Size::Within(across, down),
        (_, Fit::Cover | Fit::Fill) => Size::Covering(across, down),
        (_, Fit::Center) => {
            return Form::Middle(Middle::new(shown.own_size(), [frame.w, frame.h]));
        }
    })
}

impl LoadState {
    fn is_ready(&self) -> bool {
        matches!(self, Self::Ready(_))
    }
}

impl From<Coverage> for LoadState {
    fn from(coverage: Coverage) -> Self {
        Self::Ready(Texels::Shape(Rc::new(Shape::new(coverage))))
    }
}

impl Texels {
    fn bytes(&self, scene: &Scene) -> usize {
        match self {
            Self::Image(id) => scene.images.get(*id).map_or(0, Image::byte_len),
            Self::Shape(shape) => shape.coverage.texels.len(),
        }
    }
}

impl ImageKey {
    pub(super) fn new(shown: &ShownImage, frame: Rect, radii: Radii, blurs: &[f32]) -> Self {
        let (source, scale) = (&shown.source, shown.density);
        let form = if shown.is_shape() {
            Form::Coverage(shown.frame_in(frame, radii))
        } else {
            colors_of(shown, frame)
        };
        let memory = |bytes: &[u8]| Origin::Memory(bytes.as_ptr() as usize, bytes.len());
        let origin = match source {
            ImageSource::Pixels(image) => Origin::Memory(image.address(), image.byte_len()),
            ImageSource::Static(bytes) => memory(bytes),
            ImageSource::Bytes(bytes) => memory(bytes),
            ImageSource::File(path) => Origin::File(path.clone()),
            ImageSource::Url(url) => Origin::Url(Arc::clone(url)),
            ImageSource::System(name, weight) => Origin::System(Arc::clone(name), *weight),
            ImageSource::Drawing(sketch) => {
                Origin::Canvas(sketch.id, scale_in([frame.w, frame.h], scale).to_bits())
            }
        };
        let shading = (!blurs.is_empty()).then(|| {
            let deviations = blurs.iter().map(|blur| blur / 2.0 * scale);
            Arc::new(Shading::new(shown.frame_in(frame, radii), deviations))
        });
        Self {
            origin,
            form,
            shading,
        }
    }

    pub(super) fn has_origin_of(&self, other: &Self) -> bool {
        self.origin == other.origin
    }
}

impl DecodedImages {
    pub(super) fn ready(&self, key: &ImageKey) -> Option<&Texels> {
        match &self.entries.get(key)?.state {
            LoadState::Ready(texels) => Some(texels),
            LoadState::Decoding(_) | LoadState::Failed => None,
        }
    }

    pub(super) fn is_ready(&self, key: &ImageKey) -> bool {
        self.ready(key).is_some()
    }

    pub(super) fn state_of(&self, key: &ImageKey) -> ImageState {
        match self.entries.get(key).map(|entry| &entry.state) {
            Some(LoadState::Ready(_)) => ImageState::Shown,
            Some(LoadState::Failed) => ImageState::Failed,
            Some(LoadState::Decoding(_)) | None => ImageState::Loading,
        }
    }

    pub(super) fn part(&self, key: &ImageKey) -> Option<Rect> {
        self.entries.get(key)?.part
    }

    pub(super) fn points(&self, key: &ImageKey) -> Option<[f32; 2]> {
        self.entries.get(key)?.points
    }

    pub(super) fn shades(&self, key: &ImageKey) -> &[Rc<Shade>] {
        self.entries.get(key).map_or(&[], |entry| &entry.shades)
    }

    pub(super) fn other_size_of(&self, key: &ImageKey, scene: &Scene) -> Option<ImageKey> {
        let is_alike = |other: &&ImageKey| {
            other.has_origin_of(key) && discriminant(&other.form) == discriminant(&key.form)
        };
        let entries = self.entries.keys().filter(is_alike);
        let ready = entries.filter_map(|other| Some((self.ready(other)?.bytes(scene), other)));
        let largest = ready.max_by_key(|(bytes, _)| *bytes);
        largest.map(|(_, other)| other.clone())
    }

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

    pub(super) fn are_awaited(&self) -> bool {
        !self.requests.is_empty()
    }

    fn track_request(&mut self, key: &ImageKey) -> u64 {
        let id = self.next_request;
        self.next_request += 1;
        self.requests.insert(id, key.clone());
        id
    }

    fn request(&mut self, key: &ImageKey, source: Source, waker: Option<&Waker>) -> LoadState {
        let id = self.track_request(key);
        (self.decoder(waker)).submit(Request {
            id,
            source,
            form: key.form.clone(),
            shading: key.shading.clone(),
        });
        LoadState::Decoding(id)
    }

    fn fetch(&mut self, id: u64, url: &str, key: &ImageKey, waker: Option<&Waker>) -> Asked {
        let decoder = self.decoder(waker).submitter();
        let (form, shading) = (key.form.clone(), key.shading.clone());
        let is_answered = Arc::new(AtomicBool::new(false));
        let answered = Arc::clone(&is_answered);
        let callback = move |result: aratu_net::Result<Response>| {
            let response = result.ok().filter(Response::is_ok);
            let bytes = response.map_or_else(Vec::new, |response| response.body);
            decoder.submit(Request {
                id,
                source: Source::Bytes(bytes.into()),
                form,
                shading,
            });
            answered.store(true, Ordering::Relaxed);
        };
        let receiver = aratu_net::collect(Box::new(callback));
        let request = crate::net::send(aratu_net::Request::get(url), receiver);
        (request, is_answered)
    }

    pub(super) fn release(&mut self, scene: &mut Scene, key: &ImageKey, node: usize) {
        let Some(entry) = self.entries.get_mut(key) else {
            return;
        };
        entry.users -= 1;
        if !entry.state.is_ready() {
            entry.waiting.retain(|user| *user != node);
        }
        if entry.users > 0 {
            return;
        }
        match &entry.state {
            LoadState::Failed => {
                self.entries.remove(key);
                return;
            }
            LoadState::Decoding(request) => {
                let request = *request;
                self.entries.remove(key);
                self.requests.remove(&request);
                if let Some(decoder) = &self.decoder {
                    decoder.cancel(request);
                }
                return;
            }
            LoadState::Ready(Texels::Image(id)) if matches!(key.origin, Origin::Canvas(..)) => {
                scene.images.remove(*id);
                self.entries.remove(key);
                return;
            }
            LoadState::Ready(texels) => {
                entry.place = Some(self.shelves.keep(key.clone(), texels.bytes(scene)));
            }
        }
        self.keep_at_most(scene, MOST_KEPT);
    }

    fn keep_at_most(&mut self, scene: &mut Scene, most: usize) {
        while let Some((key, bytes)) = self.shelves.kept.take_oldest_over(most) {
            match self.entries.get_mut(&key) {
                Some(entry) if entry.lend(scene) => {
                    entry.place = Some(self.shelves.lend(key, bytes));
                }
                _ => self.forget(scene, &key),
            }
        }
        while let Some(key) = self.shelves.take_oldest_lent() {
            self.forget(scene, &key);
        }
    }

    fn forget(&mut self, scene: &mut Scene, key: &ImageKey) {
        let entry = self.entries.remove(key);
        if let Some(LoadState::Ready(Texels::Image(id))) = entry.map(|entry| entry.state) {
            scene.images.remove(id);
        }
    }

    // Whether there is one that another element can show too. One that was lent may be gone.
    pub(super) fn join(&mut self, scene: &mut Scene, key: &ImageKey, node: usize) -> bool {
        let Some(entry) = self.entries.get_mut(key) else {
            return false;
        };
        let place = entry.place.take();
        if let Some(place) = place {
            self.shelves.take(place);
        }
        if matches!(place, Some(Place::Lent(_))) && !entry.take_back(scene) {
            self.forget(scene, key);
            return false;
        }
        entry.users += 1;
        if !entry.state.is_ready() {
            entry.waiting.push(node);
        }
        true
    }
}

impl CachedImage {
    fn image<'a>(&self, scene: &'a Scene) -> Option<&'a Image> {
        match self.state {
            LoadState::Ready(Texels::Image(id)) => scene.images.get(id),
            _ => None,
        }
    }

    // Pixels that the app gave are its own.
    fn lend(&self, scene: &Scene) -> bool {
        self.is_made_here && self.image(scene).is_some_and(Image::lend)
    }

    fn take_back(&self, scene: &Scene) -> bool {
        self.image(scene).is_some_and(Image::take_back)
    }
}

fn shades_made_here(scene: &Scene, key: &ImageKey, state: &LoadState) -> Vec<Rc<Shade>> {
    let (Some(shading), LoadState::Ready(texels)) = (&key.shading, state) else {
        return Vec::new();
    };
    let shades = match texels {
        Texels::Shape(shape) => shading.of(&shape.coverage),
        Texels::Image(id) => {
            let is_of_canvas = matches!(key.origin, Origin::Canvas(..));
            let make = |image: &Image| {
                if is_of_canvas {
                    shading.of_pixels(image)
                } else {
                    shading.of_image(image, None)
                }
            };
            scene.images.get(*id).map(make).unwrap_or_default()
        }
    };
    shades.into_iter().map(Rc::new).collect()
}

impl Host {
    // Whether the image of a canvas could change along with it, which nothing else may show.
    pub(super) fn repaint(
        &mut self,
        scene: &mut Scene,
        node: usize,
        wanted: Option<&ImageKey>,
    ) -> bool {
        let shown = self
            .pictures
            .of_node
            .get(node)
            .and_then(|at| self.pictures.shown[at].as_ref());
        let (Some(shown), Some(wanted)) = (shown, wanted) else {
            return false;
        };
        let ShownImage {
            source: ImageSource::Drawing(sketch),
            key: Some(key),
            last: None,
            ..
        } = shown
        else {
            return false;
        };
        if wanted.shading.is_some() {
            return false;
        }
        let (sketch, key) = (sketch.clone(), key.clone());
        let (Origin::Canvas(_, before), Origin::Canvas(_, scale)) = (&key.origin, &wanted.origin)
        else {
            return false;
        };
        let entry = self.pictures.decoded.entries.get(&key);
        let Some(CachedImage {
            state: LoadState::Ready(Texels::Image(image)),
            part: Some(part),
            users: 1,
            ..
        }) = entry.filter(|_| before == scale)
        else {
            return false;
        };
        let image = (*image, *part);
        let Some((image, part)) = self.repaint_sketch(scene, image, &sketch) else {
            return false;
        };
        let entries = &mut self.pictures.decoded.entries;
        let entry = entries.remove(&key).map(|entry| CachedImage {
            state: LoadState::Ready(Texels::Image(image)),
            part: Some(part),
            ..entry
        });
        entries.extend(entry.map(|entry| (wanted.clone(), entry)));
        let index = self.pictures.of_node.get(node);
        if let Some(shown) = index.and_then(|at| self.pictures.shown[at].as_mut()) {
            shown.key = Some(wanted.clone());
        }
        true
    }

    pub(super) fn acquire(&mut self, scene: &mut Scene, key: &ImageKey, node: usize) {
        if self.pictures.decoded.join(scene, key, node) {
            return;
        }
        let Loaded {
            state,
            part,
            asked,
            is_made_here,
        } = self.load(scene, key, node);
        let waiting = if state.is_ready() {
            Vec::new()
        } else {
            vec![node]
        };
        let shades = shades_made_here(scene, key, &state);
        self.pictures.decoded.entries.insert(
            key.clone(),
            CachedImage {
                state,
                part,
                points: None,
                shades,
                asked,
                is_made_here,
                place: None,
                users: 1,
                waiting,
            },
        );
    }

    pub(super) fn load_again(&mut self, scene: &mut Scene, key: &ImageKey, node: usize) {
        if self.pictures.decoded.state_of(key) != ImageState::Failed {
            return;
        }
        let Loaded { state, asked, .. } = self.load(scene, key, node);
        if let Some(entry) = self.pictures.decoded.entries.get_mut(key) {
            (entry.state, entry.asked) = (state, asked);
        }
    }

    fn load(&mut self, scene: &mut Scene, key: &ImageKey, node: usize) -> Loaded {
        let index = self.pictures.of_node.get(node).expect("a shown image");
        let shown = self.pictures.shown[index].as_ref().expect("a shown image");
        let source = shown.source.clone();
        let is_given = matches!(source, ImageSource::Pixels(_) | ImageSource::Drawing(_));
        let (mut asked, mut part) = (None, None);
        let waker = self.waker.clone();
        let decoded = &mut self.pictures.decoded;
        let mut ask = |source: Source| decoded.request(key, source, waker.as_ref());
        let is_quick = is_quick(&source);
        let state = match (source, &key.form) {
            (source, Form::Coverage(frame)) if is_quick => {
                cover_now(&source, frame).map_or(LoadState::Failed, LoadState::from)
            }
            (ImageSource::Pixels(image), Form::Colors(_)) if is_quick || key.shading.is_none() => {
                LoadState::Ready(Texels::Image(scene.images.insert(image)))
            }
            (ImageSource::Pixels(image), _) => ask(Source::Pixels(image)),
            (ImageSource::System(..), _) => LoadState::Failed,
            (ImageSource::Drawing(sketch), _) => {
                let painted = match key.origin {
                    Origin::Canvas(_, scale) => {
                        self.paint_sketch(scene, node, &sketch, f32::from_bits(scale))
                    }
                    _ => None,
                };
                part = painted.map(|(_, part)| part);
                painted.map_or(LoadState::Failed, |(id, _)| {
                    LoadState::Ready(Texels::Image(id))
                })
            }
            (ImageSource::Static(bytes), _) => ask(Source::Static(bytes)),
            (ImageSource::Bytes(bytes), _) => ask(Source::Bytes(bytes)),
            (ImageSource::File(path), _) => ask(Source::File(path)),
            (ImageSource::Url(url), _) => {
                let id = decoded.track_request(key);
                asked = Some(decoded.fetch(id, &url, key, waker.as_ref()));
                LoadState::Decoding(id)
            }
        };
        Loaded {
            state,
            part,
            asked,
            is_made_here: !is_given,
        }
    }

    pub(crate) fn drop_spares(&mut self, scene: &mut Scene) {
        self.forget_sketches(scene, |_| true);
        if let Some(text) = &mut self.labels.system {
            text.forget_drawn();
        }
        self.pictures.decoded.keep_at_most(scene, 0);
    }

    pub(crate) fn take_decoded(&mut self, scene: &mut Scene, scale: f32) -> bool {
        let Some(decoder) = &self.pictures.decoded.decoder else {
            return false;
        };
        let finished: Vec<_> = decoder.finished().collect();
        if finished.is_empty() {
            return false;
        }
        for decoded in finished {
            let images = &mut self.pictures.decoded;
            let Some(key) = images.requests.remove(&decoded.id) else {
                continue;
            };
            let Some(entry) = images.entries.get_mut(&key) else {
                continue;
            };
            entry.asked = None;
            entry.shades = decoded.shades.into_iter().map(Rc::new).collect();
            entry.state = match decoded.made {
                Ok(Made::Colors(image)) => {
                    LoadState::Ready(Texels::Image(scene.images.insert(image)))
                }
                Ok(Made::Middle(image, points)) => {
                    entry.points = Some(points);
                    LoadState::Ready(Texels::Image(scene.images.insert(image)))
                }
                Ok(Made::Coverage(coverage)) => coverage.into(),
                Err(_) => LoadState::Failed,
            };
            let waiting = if entry.state.is_ready() {
                std::mem::take(&mut entry.waiting)
            } else {
                entry.waiting.clone()
            };
            for node in waiting {
                self.show_picture(scene, node, scale);
            }
        }
        true
    }
}

pub(crate) fn is_any_decoding() -> bool {
    let is_decoding = |image: &CachedImage| {
        let asked = image.asked.as_ref();
        let is_here = asked.is_none_or(|(_, answered)| answered.load(Ordering::Relaxed));
        is_here && matches!(image.state, LoadState::Decoding(_))
    };
    read(|host| host.pictures.decoded.entries.values().any(is_decoding))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use aratu_scene::SharedPixels;

    use super::*;

    #[derive(Default)]
    struct Memory {
        is_lent: AtomicBool,
        is_gone: AtomicBool,
    }

    impl Memory {
        fn is_lent(&self) -> bool {
            self.is_lent.load(Ordering::Relaxed)
        }
    }

    impl SharedPixels for Memory {
        fn copy(&self) -> Vec<u8> {
            Vec::new()
        }

        fn lend(&self) -> bool {
            self.is_lent.store(true, Ordering::Relaxed);
            true
        }

        fn take_back(&self) -> bool {
            self.is_lent.store(false, Ordering::Relaxed);
            !self.is_gone.load(Ordering::Relaxed)
        }
    }

    #[derive(Default)]
    struct Album {
        scene: Scene,
        decoded: DecodedImages,
    }

    impl Album {
        // Of nine megabytes, so that only one of them is kept.
        fn show(&mut self, name: &str, is_made_here: bool) -> (ImageKey, Arc<Memory>) {
            let memory = Arc::new(Memory::default());
            let image = Image::shared(1_500, 1_500, Arc::clone(&memory) as Arc<dyn SharedPixels>);
            let image = CachedImage {
                state: LoadState::Ready(Texels::Image(self.scene.images.insert(image))),
                part: None,
                points: None,
                shades: Vec::new(),
                asked: None,
                is_made_here,
                place: None,
                users: 1,
                waiting: Vec::new(),
            };
            let key = ImageKey {
                origin: Origin::Url(name.into()),
                form: Form::Colors(Size::Whole),
                shading: None,
            };
            self.decoded.entries.insert(key.clone(), image);
            (key, memory)
        }

        fn hide(&mut self, key: &ImageKey) {
            self.decoded.release(&mut self.scene, key, 0);
        }

        fn show_again(&mut self, key: &ImageKey) -> bool {
            self.decoded.join(&mut self.scene, key, 0)
        }
    }

    #[test]
    fn an_image_that_left_is_lent_once_others_left_after_it() {
        let mut album = Album::default();
        let [(tide, first), (reef, second)] = ["tide", "reef"].map(|name| album.show(name, true));
        album.hide(&tide);
        assert!(
            !first.is_lent(),
            "the last one stays in the memory of the app"
        );
        album.hide(&reef);
        assert!(first.is_lent() && !second.is_lent());
        assert!(album.show_again(&tide) && !first.is_lent());
        assert!(album.show_again(&reef));
    }

    #[test]
    fn an_image_that_the_system_took_is_decoded_again() {
        let mut album = Album::default();
        let [(tide, memory), (reef, _)] = ["tide", "reef"].map(|name| album.show(name, true));
        album.hide(&tide);
        album.hide(&reef);
        memory.is_gone.store(true, Ordering::Relaxed);
        assert!(!album.show_again(&tide));
        assert_eq!(
            album.scene.images.bytes(),
            1_500 * 1_500 * 4,
            "only the other"
        );
    }

    #[test]
    fn pixels_that_the_app_gave_are_not_lent() {
        let mut album = Album::default();
        let [(photo, memory), (reef, _)] = ["photo", "reef"].map(|name| album.show(name, false));
        album.hide(&photo);
        album.hide(&reef);
        assert!(!memory.is_lent() && !album.show_again(&photo));
    }

    #[test]
    fn an_app_out_of_sight_keeps_nothing_that_it_can_lend() {
        let mut album = Album::default();
        let (tide, memory) = album.show("tide", true);
        album.hide(&tide);
        album.decoded.keep_at_most(&mut album.scene, 0);
        assert!(memory.is_lent() && album.show_again(&tide));
    }
}
