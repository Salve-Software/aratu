use std::collections::VecDeque;
use std::path::PathBuf;
use std::sync::Arc;

use aratu_image::{Decoder, Request, Size, Source};
use aratu_net::{RequestHandle, Response};
use aratu_reactive::untrack;
use aratu_scene::{Corners, Image, ImageId, ImageStyle, LayerId, PictureId, Rect, Scene};
use aratu_shell::Waker;
use aratu_vector::Rasterizer;
use rustc_hash::FxHashMap;

use super::bindings::Binding;
use super::culling::CulledItem;
use super::flush::snap_from;
use super::sketches::{LastSketch, corners_in, part_of, scale_in};
use super::{Host, with};
use crate::element::media::{Fit, ImageSource, ImageSpec};
use crate::element::props::Prop;

const MAX_SPARE_BYTES: usize = 16 << 20;
const SIZE_STEP: u32 = 16;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
enum Origin {
    Memory(usize, usize),
    File(PathBuf),
    Url(Arc<str>),
    Canvas(u64, u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ImageKey {
    origin: Origin,
    size: Size,
}

enum LoadState {
    Decoding(u64),
    Ready(ImageId),
    Failed,
}

struct CachedImage {
    state: LoadState,
    part: Option<Rect>,
    asked: Option<RequestHandle>,
    users: usize,
    waiting: Vec<usize>,
}

pub(super) struct ShownImage {
    source: ImageSource,
    fit: Fit,
    layer: LayerId,
    pane: usize,
    key: Option<ImageKey>,
    last: Option<ImageKey>,
    picture: Option<PictureId>,
    image: Option<ImageId>,
    image_size: Option<[f32; 2]>,
}

#[derive(Default)]
pub(super) struct Pictures {
    pub(super) of_node: Vec<Option<usize>>,
    pub(super) changed: Vec<usize>,
    pub(super) reframed: bool,
    pub(super) shown: Vec<Option<ShownImage>>,
    pub(super) free: Vec<usize>,
    entries: FxHashMap<ImageKey, CachedImage>,
    requests: FxHashMap<u64, ImageKey>,
    next_request: u64,
    spare: VecDeque<ImageKey>,
    spare_bytes: usize,
    decoder: Option<Decoder>,
    pub(super) rasterizer: Rasterizer,
    pub(super) last_sketch: Option<LastSketch>,
    pub(super) waker: Option<Waker>,
}

impl Pictures {
    pub(super) fn was_shown(&self, node: usize) -> bool {
        let shown = self.of_node[node].and_then(|index| self.shown[index].as_ref());
        shown.is_some_and(|shown| shown.image_size.is_some())
    }

    fn decoder(&mut self) -> &Decoder {
        let waker = self.waker.clone();
        let has_window = waker.is_some();
        let place = if has_window {
            aratu_shell::share_image
        } else {
            std::convert::identity
        };
        self.decoder.get_or_insert_with(|| {
            let threads = std::thread::available_parallelism()
                .map_or(2, |cores| (cores.get() / 2).clamp(1, 4));
            Decoder::new(threads, aratu_shell::image_decoder(), place, move || {
                if let Some(waker) = &waker {
                    waker.wake();
                }
            })
        })
    }
}

impl Host {
    pub(super) fn add_picture(
        &mut self,
        (layer, pane, node): (LayerId, usize, usize),
        spec: ImageSpec,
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
        let shown = ShownImage {
            source,
            fit: spec.fit,
            layer,
            pane,
            key: None,
            last: None,
            picture: None,
            image: None,
            image_size: None,
        };
        let pictures = &mut self.pictures;
        let index = if let Some(index) = pictures.free.pop() {
            pictures.shown[index] = Some(shown);
            index
        } else {
            pictures.shown.push(Some(shown));
            pictures.shown.len() - 1
        };
        self.pictures.of_node[node] = Some(index);
        self.track_item(pane, CulledItem::Image(node));
    }

    pub(super) fn change_picture(
        &mut self,
        node: usize,
        spec: ImageSpec,
        bindings: &mut Vec<Binding>,
    ) {
        match spec.source {
            Prop::Fixed(source) => self.set_image(node, source),
            Prop::Reactive(read) => bindings.push(Binding::Image(node, read)),
        }
        let shown = self.pictures.of_node[node].and_then(|at| self.pictures.shown[at].as_mut());
        if let Some(shown) = shown {
            shown.fit = spec.fit;
            self.pictures.changed.push(node);
        }
    }

    pub(super) fn move_picture(
        &mut self,
        scene: &mut Scene,
        node: usize,
        layer: LayerId,
    ) -> Option<LayerId> {
        let shown = self.pictures.shown[self.pictures.of_node[node]?].as_mut()?;
        let from = std::mem::replace(&mut shown.layer, layer);
        if let Some(picture) = shown.picture.take() {
            scene[from].pictures.remove(picture);
        }
        self.pending.unculled.push(CulledItem::Image(node));
        Some(from)
    }

    pub(super) fn set_pane_of_picture(&mut self, node: usize, pane: usize) {
        let shown = self.pictures.of_node[node].map(|index| &mut self.pictures.shown[index]);
        if let Some(shown) = shown.and_then(Option::as_mut) {
            shown.pane = pane;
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
        let is_wanted = near && frame.w > 0.0 && frame.h > 0.0;
        let wanted = is_wanted.then(|| key_of(&shown.source, shown.fit, frame, scale * detail));
        if shown.key != wanted && !self.repaint(scene, node, wanted.as_ref()) {
            let shown = self.pictures.shown[index].as_mut().expect("a shown image");
            let (now, last) = (shown.key.take(), shown.last.take());
            let mut stays = None;
            for key in [now, last].into_iter().flatten() {
                let same = wanted
                    .as_ref()
                    .is_some_and(|wanted| wanted.origin == key.origin);
                if stays.is_none() && same && self.is_ready(&key) {
                    stays = Some(key);
                } else {
                    self.release(scene, &key, node);
                }
            }
            if let Some(key) = &wanted {
                self.acquire(scene, key, node);
                if stays.is_none() && !self.is_ready(key) {
                    stays = self.other_size_of(key, scene);
                    if let Some(other) = &stays {
                        self.acquire(scene, other, node);
                    }
                }
            }
            if let Some(shown) = self.pictures.shown[index].as_mut() {
                (shown.key, shown.last) = (wanted, stays);
            }
        }
        self.show_picture(scene, node, scale);
    }

    // Whether the image of a canvas could change along with it, which nothing else may show.
    fn repaint(&mut self, scene: &mut Scene, node: usize, wanted: Option<&ImageKey>) -> bool {
        let shown = self.pictures.of_node[node].and_then(|at| self.pictures.shown[at].as_ref());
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
        let (sketch, key) = (sketch.clone(), key.clone());
        let (Origin::Canvas(_, before), Origin::Canvas(_, scale)) = (&key.origin, &wanted.origin)
        else {
            return false;
        };
        let entry = self.pictures.entries.get(&key);
        let Some(CachedImage {
            state: LoadState::Ready(image),
            part: Some(part),
            users: 1,
            ..
        }) = entry.filter(|_| before == scale)
        else {
            return false;
        };
        let image = (*image, *part);
        let Some((image, part)) = self.repaint_sketch(scene, node, image, &sketch) else {
            return false;
        };
        let pictures = &mut self.pictures;
        let entry = pictures.entries.remove(&key).map(|entry| CachedImage {
            state: LoadState::Ready(image),
            part: Some(part),
            ..entry
        });
        pictures
            .entries
            .extend(entry.map(|entry| (wanted.clone(), entry)));
        let index = pictures.of_node[node];
        if let Some(shown) = index.and_then(|at| pictures.shown[at].as_mut()) {
            shown.key = Some(wanted.clone());
        }
        true
    }

    fn show_picture(&mut self, scene: &mut Scene, node: usize, scale: f32) {
        let Some(index) = self.pictures.of_node[node] else {
            return;
        };
        let frame = self.nodes.frames[node];
        let shown = self.pictures.shown[index].as_ref().expect("a shown image");
        let made = shown.key.as_ref().and_then(|key| self.image_ready(key));
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        if let Some(last) = shown.last.take_if(|_| made.is_some()) {
            self.release(scene, &last, node);
        }
        let shown = self.pictures.shown[index].as_ref().expect("a shown image");
        let part = shown
            .key
            .as_ref()
            .and_then(|key| self.pictures.entries.get(key)?.part);
        let look = &self.boxes.styles[node];
        let (radius, corners) = (look.corner_radius(), look.rounded());
        let corners = part.map_or(corners, |part| corners_in(frame, part, corners));
        let frame = part.map_or(frame, |part| part_of(frame, part));
        let ready = made.or_else(|| self.image_ready(shown.last.as_ref()?));
        let corner = self.panes.corner_of(shown.layer);
        let image = ready.and_then(|id| Some((id, scene.images.get(id)?)));
        let size = image.map(|(_, image)| [image.width(), image.height()]);
        let placed = image.zip(size).and_then(|((id, _), size)| {
            (frame.w > 0.0 && frame.h > 0.0).then(|| {
                let (rect, style) = fitted(frame, size, shown.fit, (radius, corners), id);
                (snap_from(corner, rect, scale), style)
            })
        });
        if let Some(size) = size {
            self.note_size_of_image(node, size);
        }
        let shown = self.pictures.shown[index].as_mut().expect("a shown image");
        let is_other = std::mem::replace(&mut shown.image, ready) != ready;
        let pictures = &mut scene[shown.layer].pictures;
        match (placed, shown.picture) {
            (Some((rect, style)), Some(picture)) if pictures.contains(picture) => {
                pictures.set_rect(picture, rect);
                pictures.set_style(picture, style);
                if is_other {
                    pictures.touch(picture);
                }
            }
            (Some((rect, style)), _) => shown.picture = Some(pictures.insert(rect, style)),
            (None, Some(picture)) => {
                pictures.remove(picture);
                shown.picture = None;
            }
            (None, None) => {}
        }
    }

    fn note_size_of_image(&mut self, node: usize, size: [u32; 2]) {
        let clips = self.clips(node);
        let index = self.pictures.of_node[node];
        let Some(shown) = index.and_then(|at| self.pictures.shown[at].as_mut()) else {
            return;
        };
        let size = Some(size.map(|side| side as f32));
        let is_other = std::mem::replace(&mut shown.image_size, size) != size;
        self.pictures.reframed |= is_other && clips && shown.fit == Fit::Contain;
    }

    pub(super) fn painted_frame(&self, node: usize) -> Rect {
        let frame = self.nodes.frames[node];
        let shown = self.pictures.of_node[node];
        let shown = shown.and_then(|index| self.pictures.shown[index].as_ref());
        let is_bare = |shown: &&ShownImage| shown.fit == Fit::Contain && !self.paints_box(node);
        let size = shown.filter(is_bare).and_then(|shown| shown.image_size);
        size.map_or(frame, |size| contained(frame, size))
    }

    pub(super) fn is_whole_in_a_box(&self, node: usize) -> bool {
        let shown = self.pictures.of_node[node];
        let shown = shown.and_then(|index| self.pictures.shown[index].as_ref());
        let is_whole = shown.is_some_and(|shown| shown.fit == Fit::Contain);
        is_whole && self.paints_box(node)
    }

    fn paints_box(&self, node: usize) -> bool {
        self.boxes.quads[node].is_some() && !self.boxes.styles[node].is_transparent()
    }

    pub(super) fn size_of_picture(&self, node: usize) -> Option<[f32; 2]> {
        let shown = self.pictures.shown[self.pictures.of_node[node]?].as_ref();
        shown?.image_size
    }

    fn other_size_of(&self, key: &ImageKey, scene: &Scene) -> Option<ImageKey> {
        let entries = self.pictures.entries.keys();
        let ready = entries.filter(|other| other.origin == key.origin);
        let ready = ready.filter_map(|other| {
            let image = scene.images.get(self.image_ready(other)?)?;
            Some((image.byte_len(), other))
        });
        let largest = ready.max_by_key(|(bytes, _)| *bytes);
        largest.map(|(_, other)| other.clone())
    }

    fn image_ready(&self, key: &ImageKey) -> Option<ImageId> {
        match self.pictures.entries.get(key)?.state {
            LoadState::Ready(id) => Some(id),
            LoadState::Decoding(_) | LoadState::Failed => None,
        }
    }

    fn is_ready(&self, key: &ImageKey) -> bool {
        self.image_ready(key).is_some()
    }

    fn acquire(&mut self, scene: &mut Scene, key: &ImageKey, node: usize) {
        let pictures = &mut self.pictures;
        if let Some(entry) = pictures.entries.get_mut(key) {
            if entry.users == 0
                && let Some(at) = pictures.spare.iter().position(|spare| spare == key)
            {
                pictures.spare.remove(at);
                if let LoadState::Ready(id) = entry.state {
                    pictures.spare_bytes -= scene.images.get(id).map_or(0, Image::byte_len);
                }
            }
            entry.users += 1;
            if matches!(entry.state, LoadState::Decoding(_)) {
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
        let (mut asked, mut part) = (None, None);
        let state = match source {
            ImageSource::Pixels(image) => LoadState::Ready(scene.images.insert(image)),
            ImageSource::Drawing(sketch) => {
                let painted = match key.origin {
                    Origin::Canvas(_, scale) => {
                        self.paint_sketch(scene, node, &sketch, f32::from_bits(scale))
                    }
                    _ => None,
                };
                part = painted.map(|(_, part)| part);
                painted.map_or(LoadState::Failed, |(id, _)| LoadState::Ready(id))
            }
            ImageSource::Static(bytes) => self.request_image(key, Source::Static(bytes)),
            ImageSource::Bytes(bytes) => self.request_image(key, Source::Bytes(bytes)),
            ImageSource::File(path) => self.request_image(key, Source::File(path)),
            ImageSource::Url(url) => {
                let id = self.track_request(key);
                asked = Some(self.fetch_image(id, &url, key.size));
                LoadState::Decoding(id)
            }
        };
        let waiting = match state {
            LoadState::Decoding(_) => vec![node],
            LoadState::Ready(_) | LoadState::Failed => Vec::new(),
        };
        self.pictures.entries.insert(
            key.clone(),
            CachedImage {
                state,
                part,
                asked,
                users: 1,
                waiting,
            },
        );
    }

    fn track_request(&mut self, key: &ImageKey) -> u64 {
        let pictures = &mut self.pictures;
        let id = pictures.next_request;
        pictures.next_request += 1;
        pictures.requests.insert(id, key.clone());
        id
    }

    fn request_image(&mut self, key: &ImageKey, source: Source) -> LoadState {
        let id = self.track_request(key);
        let size = key.size;
        (self.pictures.decoder()).submit(Request { id, source, size });
        LoadState::Decoding(id)
    }

    fn fetch_image(&mut self, id: u64, url: &str, size: Size) -> RequestHandle {
        let decoder = self.pictures.decoder().submitter();
        let callback = move |result: aratu_net::Result<Response>| {
            let response = result.ok().filter(Response::is_ok);
            let bytes = response.map_or_else(Vec::new, |response| response.body);
            let source = Source::Bytes(bytes.into());
            decoder.submit(Request { id, source, size });
        };
        let receiver = aratu_net::collect(Box::new(callback));
        crate::net::send(aratu_net::Request::get(url), receiver)
    }

    fn release(&mut self, scene: &mut Scene, key: &ImageKey, node: usize) {
        let pictures = &mut self.pictures;
        let Some(entry) = pictures.entries.get_mut(key) else {
            return;
        };
        entry.users -= 1;
        if matches!(entry.state, LoadState::Decoding(_)) {
            entry.waiting.retain(|user| *user != node);
        }
        if entry.users > 0 {
            return;
        }
        if matches!(entry.state, LoadState::Failed) {
            pictures.entries.remove(key);
            return;
        }
        if let LoadState::Decoding(request) = entry.state {
            pictures.entries.remove(key);
            pictures.requests.remove(&request);
            if let Some(decoder) = &pictures.decoder {
                decoder.cancel(request);
            }
            return;
        }
        if let LoadState::Ready(id) = entry.state {
            if matches!(key.origin, Origin::Canvas(..)) {
                pictures.entries.remove(key);
                scene.images.remove(id);
                return;
            }
            pictures.spare_bytes += scene.images.get(id).map_or(0, Image::byte_len);
        }
        pictures.spare.push_back(key.clone());
        self.trim_spares(scene);
    }

    pub(super) fn drop_spares(&mut self, scene: &mut Scene) {
        self.forget_last_sketch(scene, |_| true);
        self.trim_spares_to(scene, 0);
    }

    fn trim_spares(&mut self, scene: &mut Scene) {
        self.trim_spares_to(scene, MAX_SPARE_BYTES);
    }

    fn trim_spares_to(&mut self, scene: &mut Scene, most: usize) {
        let pictures = &mut self.pictures;
        while pictures.spare_bytes > most || (most == 0 && !pictures.spare.is_empty()) {
            let Some(oldest) = pictures.spare.pop_front() else {
                break;
            };
            if let Some(entry) = pictures.entries.remove(&oldest)
                && let LoadState::Ready(id) = entry.state
                && let Some(image) = scene.images.remove(id)
            {
                pictures.spare_bytes -= image.byte_len();
            }
        }
    }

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
                    let bytes = image.byte_len();
                    let id = scene.images.insert(image);
                    if entry.users == 0 {
                        self.pictures.spare_bytes += bytes;
                    }
                    LoadState::Ready(id)
                }
                Err(_) => LoadState::Failed,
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

fn key_of(source: &ImageSource, fit: Fit, frame: Rect, scale: f32) -> ImageKey {
    let pixels = |length: f32| {
        let least = (length * scale).ceil() as u32;
        least.next_multiple_of(SIZE_STEP).max(1)
    };
    let (across, down) = (pixels(frame.w), pixels(frame.h));
    let size = match (source, fit) {
        (ImageSource::Pixels(_) | ImageSource::Drawing(_), _) => Size::Whole,
        (_, Fit::Contain) => Size::Within(across, down),
        (_, Fit::Cover | Fit::Fill) => Size::Covering(across, down),
    };
    let memory = |bytes: &[u8]| Origin::Memory(bytes.as_ptr() as usize, bytes.len());
    let origin = match source {
        ImageSource::Pixels(image) => Origin::Memory(image.address(), image.byte_len()),
        ImageSource::Static(bytes) => memory(bytes),
        ImageSource::Bytes(bytes) => memory(bytes),
        ImageSource::File(path) => Origin::File(path.clone()),
        ImageSource::Url(url) => Origin::Url(Arc::clone(url)),
        ImageSource::Drawing(sketch) => Origin::Canvas(sketch.id, scale_in(frame, scale).to_bits()),
    };
    ImageKey { origin, size }
}

pub(super) fn contained(frame: Rect, [across, down]: [f32; 2]) -> Rect {
    let ratio = f32::min(frame.w / across, frame.h / down);
    let (w, h) = (across * ratio, down * ratio);
    let x = frame.x + (frame.w - w) / 2.0;
    let y = frame.y + (frame.h - h) / 2.0;
    Rect::new(x, y, w, h)
}

fn fitted(
    frame: Rect,
    [width, height]: [u32; 2],
    fit: Fit,
    (radius, corners): (f32, Corners),
    image: ImageId,
) -> (Rect, ImageStyle) {
    let (across, down) = (width as f32, height as f32);
    let whole = [0, 0, width as u16, height as u16];
    let (rect, source) = match fit {
        Fit::Fill => (frame, whole),
        Fit::Contain => (contained(frame, [across, down]), whole),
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
    let style = ImageStyle::new(image.slot(), source).radius(radius);
    let style = style.corners(corners);
    match fit {
        Fit::Fill => (rect, style),
        Fit::Contain | Fit::Cover => (rect, style.keeps_proportions()),
    }
}

pub(crate) fn set_waker(waker: Waker) {
    with(|host| host.pictures.waker = Some(waker));
}

pub(crate) fn is_any_decoding() -> bool {
    let is_decoding = |image: &CachedImage| {
        let is_here = image.asked.is_none();
        is_here && matches!(image.state, LoadState::Decoding(_))
    };
    with(|host| host.pictures.entries.values().any(is_decoding))
}
