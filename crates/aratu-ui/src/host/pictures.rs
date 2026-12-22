use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use aratu_image::{Decoder, Request, Size, Source};
use aratu_net::{Answer, RequestHandle};
use aratu_reactive::untrack;
use aratu_scene::{Corners, ImageId, ImageStyle, LayerId, PictureId, Rect, Scene};
use aratu_shell::Waker;
use rustc_hash::FxHashMap;

use super::bindings::Binding;
use super::light::Thing;
use super::placing::snap;
use super::{Host, with};
use crate::element::fillings::{Fit, ImageSource, PictureSpec};
use crate::element::props::Prop;

/// Pixels of decoded images that no element shows are kept up to this many bytes.
const SPARE_BYTES: usize = 16 << 20;
/// Decoded sizes are multiples of this many pixels, so nearly equal boxes share one decode.
const SIZE_STEP: u32 = 16;

/// Where an image came from, by address for what is in memory.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Origin {
    Memory(usize, usize),
    File(PathBuf),
    Url(Arc<str>),
}

/// A decoded image: its origin and the size in pixels it was made for.
#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct Key {
    origin: Origin,
    size: Size,
}

enum State {
    Decoding(u64),
    Ready(ImageId),
    Failed,
}

/// A decoded image or one on its way, what asked for it from afar, and the elements that show it or
/// wait for it.
struct Entry {
    state: State,
    asked: Option<RequestHandle>,
    users: usize,
    waiting: Vec<usize>,
}

/// The image an element shows, how it fills it, the same at its last size until ready, its picture.
pub(super) struct Shown {
    source: ImageSource,
    fit: Fit,
    round: (f32, Corners),
    layer: LayerId,
    pane: usize,
    key: Option<Key>,
    last: Option<Key>,
    picture: Option<PictureId>,
}

/// The images elements show, shared by origin and size, with spares up to `SPARE_BYTES`.
#[derive(Default)]
pub(super) struct Pictures {
    pub(super) of_node: Vec<Option<usize>>,
    pub(super) changed: Vec<usize>,
    pub(super) shown: Vec<Option<Shown>>,
    pub(super) free: Vec<usize>,
    entries: FxHashMap<Key, Entry>,
    requests: FxHashMap<u64, Key>,
    next_request: u64,
    spare: VecDeque<Key>,
    spare_bytes: usize,
    decoder: Option<Decoder>,
    pub(super) waker: Option<Waker>,
}

impl Pictures {
    fn decoder(&mut self) -> &Decoder {
        let waker = self.waker.clone();
        self.decoder.get_or_insert_with(|| {
            let threads = std::thread::available_parallelism()
                .map_or(2, |cores| (cores.get() / 2).clamp(1, 4));
            Decoder::new(threads, aratu_shell::image_decoder(), move || {
                if let Some(waker) = &waker {
                    waker.wake();
                }
            })
        })
    }
}

impl Host {
    /// Has a node show an image in its box, and any other that takes its place.
    pub(super) fn add_picture(
        &mut self,
        scene: &mut Scene,
        (pane, node): (usize, usize),
        spec: PictureSpec,
        round: (f32, Corners),
        bindings: &mut Vec<Binding>,
    ) {
        let source = match spec.source {
            Prop::Fixed(source) => source,
            Prop::Reactive(read) => {
                let first = untrack(&read);
                bindings.push(Binding::Image(node, read));
                first
            }
        };
        let layer = self.layer_in(scene, pane);
        let shown = Shown {
            source,
            fit: spec.fit,
            round,
            layer,
            pane,
            key: None,
            last: None,
            picture: None,
        };
        let pictures = &mut self.pictures;
        let index = match pictures.free.pop() {
            Some(index) => {
                pictures.shown[index] = Some(shown);
                index
            }
            None => {
                pictures.shown.push(Some(shown));
                pictures.shown.len() - 1
            }
        };
        self.pictures.of_node[node] = Some(index);
        self.hold(pane, Thing::Image(node));
    }

    /// Has the picture of an element go in another layer the next time it is shown.
    pub(super) fn part_picture(&mut self, scene: &mut Scene, node: usize, layer: LayerId) {
        let shown = self.pictures.of_node[node].and_then(|at| self.pictures.shown[at].as_mut());
        if let Some(shown) = shown {
            if let Some(picture) = shown.picture.take() {
                scene[shown.layer].pictures.remove(picture);
            }
            shown.layer = layer;
        }
    }

    pub(super) fn pane_of_image(&self, node: usize) -> Option<usize> {
        let shown = self.pictures.shown[self.pictures.of_node[node]?].as_ref()?;
        Some(shown.pane)
    }

    pub(super) fn set_image(&mut self, node: usize, source: ImageSource) {
        let Some(index) = self.pictures.of_node[node] else {
            return;
        };
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        if shown.source != source {
            shown.source = source;
            self.pictures.changed.push(node);
        }
    }

    /// Gives an element `near` sight the image for its box, `detail` times finer, decoded if need be.
    pub(super) fn place_picture(
        &mut self,
        scene: &mut Scene,
        node: usize,
        near: bool,
        scale: f32,
        detail: f32,
    ) {
        let Some(index) = self.pictures.of_node[node] else {
            return;
        };
        let frame = self.nodes.frames[node];
        let shown = self.pictures.shown[index].as_ref().expect("a shown image");
        let wanted = (near && frame.w > 0.0 && frame.h > 0.0).then(|| {
            let pixels = |length: f32| {
                ((length * scale * detail).ceil() as u32)
                    .next_multiple_of(SIZE_STEP)
                    .max(1)
            };
            let (across, down) = (pixels(frame.w), pixels(frame.h));
            let size = match shown.fit {
                Fit::Contain => Size::Within(across, down),
                Fit::Cover | Fit::Fill => Size::Covering(across, down),
            };
            key_of(&shown.source, size)
        });
        if shown.key != wanted {
            let shown = self.pictures.shown[index].as_mut().expect("a shown image");
            let (now, last) = (shown.key.take(), shown.last.take());
            let mut stays = None;
            for key in [now, last].into_iter().flatten() {
                let same = wanted
                    .as_ref()
                    .is_some_and(|wanted| wanted.origin == key.origin);
                match stays.is_none() && same && self.is_ready(&key) {
                    true => stays = Some(key),
                    false => self.release(scene, &key, node),
                }
            }
            if let Some(key) = &wanted {
                self.acquire(scene, key, node);
            }
            if let Some(shown) = self.pictures.shown[index].as_mut() {
                (shown.key, shown.last) = (wanted, stays);
            }
        }
        self.show_picture(scene, node, scale);
    }

    /// Puts the element's picture where its fit says, or takes it out while there is no image.
    fn show_picture(&mut self, scene: &mut Scene, node: usize, scale: f32) {
        let Some(index) = self.pictures.of_node[node] else {
            return;
        };
        let frame = self.nodes.frames[node];
        let shown = self.pictures.shown[index].as_ref().expect("a shown image");
        let made = shown.key.as_ref().and_then(|key| self.ready(key));
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        if let Some(last) = shown.last.take_if(|_| made.is_some()) {
            self.release(scene, &last, node);
        }
        let shown = self.pictures.shown[index].as_ref().expect("a shown image");
        let ready = made.or_else(|| self.ready(shown.last.as_ref()?));
        let placed = ready.and_then(|id| {
            let image = scene.images.get(id)?;
            let size = (image.width(), image.height());
            (frame.w > 0.0 && frame.h > 0.0)
                .then(|| fitted(frame, size, shown.fit, shown.round, id, scale))
        });
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        let pictures = &mut scene[shown.layer].pictures;
        match (placed, shown.picture) {
            (Some((rect, style)), Some(picture)) if pictures.contains(picture) => {
                pictures.set_rect(picture, rect);
                pictures.set_style(picture, style);
            }
            (Some((rect, style)), _) => shown.picture = Some(pictures.insert(rect, style)),
            (None, Some(picture)) => {
                pictures.remove(picture);
                shown.picture = None;
            }
            (None, None) => {}
        }
    }

    fn ready(&self, key: &Key) -> Option<ImageId> {
        match self.pictures.entries.get(key)?.state {
            State::Ready(id) => Some(id),
            State::Decoding(_) | State::Failed => None,
        }
    }

    fn is_ready(&self, key: &Key) -> bool {
        self.ready(key).is_some()
    }

    fn acquire(&mut self, scene: &mut Scene, key: &Key, node: usize) {
        let pictures = &mut self.pictures;
        if let Some(entry) = pictures.entries.get_mut(key) {
            if entry.users == 0
                && let Some(at) = pictures.spare.iter().position(|spare| spare == key)
            {
                pictures.spare.remove(at);
                if let State::Ready(id) = entry.state {
                    pictures.spare_bytes -=
                        scene.images.get(id).map_or(0, |image| image.pixels().len());
                }
            }
            entry.users += 1;
            if matches!(entry.state, State::Decoding(_)) {
                entry.waiting.push(node);
            }
            return;
        }
        let index = self.pictures.of_node[node].expect("a shown image");
        let source = self.pictures.shown[index]
            .as_ref()
            .expect("a shown image")
            .source
            .clone();
        let mut asked = None;
        let state = match source {
            ImageSource::Pixels(image) => State::Ready(scene.images.insert(image)),
            ImageSource::Static(bytes) => self.request(key, Source::Static(bytes)),
            ImageSource::Bytes(bytes) => self.request(key, Source::Bytes(bytes)),
            ImageSource::File(path) => self.request(key, Source::File(path)),
            ImageSource::Url(url) => {
                let id = self.expect(key);
                asked = Some(self.ask(id, &url, key.size));
                State::Decoding(id)
            }
        };
        let waiting = match state {
            State::Decoding(_) => vec![node],
            State::Ready(_) | State::Failed => Vec::new(),
        };
        self.pictures.entries.insert(
            key.clone(),
            Entry {
                state,
                asked,
                users: 1,
                waiting,
            },
        );
    }

    /// The number of a request whose result is for a key.
    fn expect(&mut self, key: &Key) -> u64 {
        let pictures = &mut self.pictures;
        let id = pictures.next_request;
        pictures.next_request += 1;
        pictures.requests.insert(id, key.clone());
        id
    }

    fn request(&mut self, key: &Key, source: Source) -> State {
        let id = self.expect(key);
        let size = key.size;
        (self.pictures.decoder()).submit(Request { id, source, size });
        State::Decoding(id)
    }

    /// Asks a server for an image, which goes to be decoded from the thread it comes on. One that
    /// does not come goes there as nothing, which is no image.
    fn ask(&mut self, id: u64, url: &str, size: Size) -> RequestHandle {
        let decoder = self.pictures.decoder().submitter();
        let hear = move |answer: Answer| {
            let answer = answer.ok().filter(aratu_net::Response::is_ok);
            let bytes = answer.map_or_else(Vec::new, |answer| answer.body);
            let source = Source::Bytes(bytes.into());
            decoder.submit(Request { id, source, size });
        };
        crate::net::send(aratu_net::Request::get(url), Box::new(hear))
    }

    fn release(&mut self, scene: &mut Scene, key: &Key, node: usize) {
        let pictures = &mut self.pictures;
        let Some(entry) = pictures.entries.get_mut(key) else {
            return;
        };
        entry.users -= 1;
        if matches!(entry.state, State::Decoding(_)) {
            entry.waiting.retain(|user| *user != node);
        }
        if entry.users > 0 {
            return;
        }
        if matches!(entry.state, State::Failed) {
            pictures.entries.remove(key);
            return;
        }
        if let State::Decoding(request) = entry.state {
            pictures.entries.remove(key);
            pictures.requests.remove(&request);
            if let Some(decoder) = &pictures.decoder {
                decoder.cancel(request);
            }
            return;
        }
        if let State::Ready(id) = entry.state {
            pictures.spare_bytes += scene.images.get(id).map_or(0, |image| image.pixels().len());
        }
        pictures.spare.push_back(key.clone());
        self.trim_spares(scene);
    }

    /// Removes every image no element shows.
    pub(super) fn let_go_of_spares(&mut self, scene: &mut Scene) {
        self.trim_spares_to(scene, 0);
    }

    /// Removes the oldest spare images until the others fit in `SPARE_BYTES`.
    fn trim_spares(&mut self, scene: &mut Scene) {
        self.trim_spares_to(scene, SPARE_BYTES);
    }

    fn trim_spares_to(&mut self, scene: &mut Scene, most: usize) {
        let pictures = &mut self.pictures;
        while pictures.spare_bytes > most || (most == 0 && !pictures.spare.is_empty()) {
            let Some(oldest) = pictures.spare.pop_front() else {
                break;
            };
            if let Some(entry) = pictures.entries.remove(&oldest)
                && let State::Ready(id) = entry.state
                && let Some(image) = scene.images.remove(id)
            {
                pictures.spare_bytes -= image.pixels().len();
            }
        }
    }

    /// Takes the images the decoder finished into the scene and shows them; `true` if any.
    pub(super) fn take_decoded(&mut self, scene: &mut Scene, scale: f32) -> bool {
        let Some(decoder) = &self.pictures.decoder else {
            return false;
        };
        let finished: Vec<_> = decoder.finished().collect();
        if finished.is_empty() {
            return false;
        }
        for decoded in finished {
            let Some(key) = self.pictures.requests.remove(&decoded.id) else {
                continue;
            };
            let Some(entry) = self.pictures.entries.get_mut(&key) else {
                continue;
            };
            entry.asked = None;
            entry.state = match decoded.image {
                Ok(image) => {
                    let bytes = image.pixels().len();
                    let id = scene.images.insert(image);
                    if entry.users == 0 {
                        self.pictures.spare_bytes += bytes;
                    }
                    State::Ready(id)
                }
                Err(_) => State::Failed,
            };
            for node in std::mem::take(&mut entry.waiting) {
                self.show_picture(scene, node, scale);
            }
        }
        self.trim_spares(scene);
        true
    }

    pub(super) fn remove_picture(&mut self, scene: &mut Scene, node: usize) {
        let Some(index) = self.pictures.of_node[node].take() else {
            return;
        };
        let Some(shown) = self.pictures.shown[index].take() else {
            return;
        };
        if let Some(picture) = shown.picture {
            scene[shown.layer].pictures.remove(picture);
        }
        for key in [&shown.key, &shown.last].into_iter().flatten() {
            self.release(scene, key, node);
        }
        self.pictures.free.push(index);
        self.leave_layer(scene, shown.layer);
    }
}

fn key_of(source: &ImageSource, size: Size) -> Key {
    let memory = |bytes: &[u8]| Origin::Memory(bytes.as_ptr() as usize, bytes.len());
    let origin = match source {
        ImageSource::Pixels(image) => memory(image.pixels()),
        ImageSource::Static(bytes) => memory(bytes),
        ImageSource::Bytes(bytes) => memory(bytes),
        ImageSource::File(path) => Origin::File(path.clone()),
        ImageSource::Url(url) => Origin::Url(Arc::clone(url)),
    };
    let size = match source {
        ImageSource::Pixels(_) => Size::Whole,
        _ => size,
    };
    Key { origin, size }
}

/// The rectangle and style of a picture showing an image of `size` texels in `frame`.
fn fitted(
    frame: Rect,
    (width, height): (u32, u32),
    fit: Fit,
    (radius, corners): (f32, Corners),
    image: ImageId,
    scale: f32,
) -> (Rect, ImageStyle) {
    let (across, down) = (width as f32, height as f32);
    let whole = [0, 0, width as u16, height as u16];
    let (rect, source) = match fit {
        Fit::Fill => (frame, whole),
        Fit::Contain => {
            let ratio = f32::min(frame.w / across, frame.h / down);
            let (w, h) = (across * ratio, down * ratio);
            let x = frame.x + (frame.w - w) / 2.0;
            let y = frame.y + (frame.h - h) / 2.0;
            (Rect::new(x, y, w, h), whole)
        }
        Fit::Cover => {
            let ratio = f32::max(frame.w / across, frame.h / down);
            let (w, h) = (
                (frame.w / ratio).round().clamp(1.0, across),
                (frame.h / ratio).round().clamp(1.0, down),
            );
            let x = ((across - w) / 2.0).round();
            let y = ((down - h) / 2.0).round();
            (frame, [x as u16, y as u16, w as u16, h as u16])
        }
    };
    let style = ImageStyle::new(image.slot(), source);
    (snap(rect, scale), style.radius(radius).corners(corners))
}

/// Who decoders wake when an image is ready to be shown.
pub(crate) fn set_waker(waker: Waker) {
    with(|host| host.pictures.waker = Some(waker));
}
