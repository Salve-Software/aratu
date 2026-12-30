//! The images that elements show, decoded once for each size that they are shown at, and kept for a
//! while after the last of those elements left.

use std::hash::BuildHasher;
use std::mem::discriminant;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::Arc;

use aratu_image::{Coverage, Decoder, Fit, Form, Made, Middle, Shade, Shading, Size};
use aratu_scene::{Image, ImageId, Radii, Rect, Scene};
use aratu_shell::Waker;
use aratu_text::Weight;
use rustc_hash::{FxBuildHasher, FxHashMap};

use super::ShownImage;
use super::downloads::Asked;
use super::loading::{ImageReader, Loaded};
use super::moving::Moving;
use super::shapes::Shape;
use super::shelves::{MOST_KEPT, Place, Shelves};
use super::taped::Taped;
use crate::element::media::{ImageSource, ImageState};
use crate::host::sketches::scale_in;
use crate::host::{Host, read};
use crate::net::network;

const SIZE_STEP: u32 = 16;

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) enum Origin {
    Memory(usize, usize),
    File(PathBuf),
    Url(Arc<str>),
    System(Arc<str>, Weight),
    Canvas(u64, u32),
}

#[derive(Clone, Debug, PartialEq, Eq, Hash)]
pub(super) struct ImageKey {
    pub(super) origin: Origin,
    pub(super) form: Form,
    pub(super) shading: Option<Arc<Shading>>,
}

#[derive(Clone)]
pub(super) enum Texels {
    Image(ImageId),
    Shape(Rc<Shape>),
}

pub(super) enum LoadState {
    Decoding(u64),
    Ready(Texels),
    Failed,
    Lost,
}

pub(super) struct CachedImage {
    pub(super) state: LoadState,
    part: Option<Rect>,
    points: Option<[f32; 2]>,
    shades: Vec<Rc<Shade>>,
    pub(super) asked: Option<Asked>,
    is_made_here: bool,
    place: Option<Place>,
    users: usize,
    waiting: Vec<usize>,
}

#[derive(Default)]
pub(super) struct DecodedImages {
    pub(super) entries: FxHashMap<ImageKey, CachedImage>,
    pub(super) requests: FxHashMap<u64, ImageKey>,
    pub(super) next_request: u64,
    pub(super) moving: Vec<Moving>,
    shelves: Shelves,
    whole: FxHashMap<u64, ImageKey>,
    given_back: Vec<ImageKey>,
    pub(super) reader: Option<ImageReader>,
    pub(super) decoder: Option<Decoder>,
    pub(super) taped: Taped,
}

fn in_steps(length: f32, density: f32) -> u32 {
    let least = (length * density).ceil() as u32;
    least.next_multiple_of(SIZE_STEP).max(1)
}

fn colors_of(shown: &ShownImage, frame: Rect) -> Form {
    let [across, down] = [frame.w, frame.h].map(|side| in_steps(side, shown.density));
    Form::Colors(match (&shown.source, shown.fit) {
        (ImageSource::Pixels(_) | ImageSource::Drawing(_), _) => Size::Whole,
        (_, Fit::Contain) => Size::Within(across, down),
        (_, Fit::Cover | Fit::Fill) => Size::Covering(across, down),
        (_, Fit::Center) => {
            return Form::Middle(Middle::new(shown.own_size(), [frame.w, frame.h]));
        }
    })
}

fn origin_of(source: &ImageSource, size: [f32; 2], density: f32) -> Origin {
    let memory = |bytes: &[u8]| Origin::Memory(bytes.as_ptr() as usize, bytes.len());
    match source {
        ImageSource::Pixels(image) => Origin::Memory(image.address(), image.byte_len()),
        ImageSource::Static(bytes) => memory(bytes),
        ImageSource::Bytes(bytes) => memory(bytes),
        ImageSource::File(path) => Origin::File(path.clone()),
        ImageSource::Url(url) => Origin::Url(Arc::clone(url)),
        ImageSource::System(name, weight) => Origin::System(Arc::clone(name), *weight),
        ImageSource::Drawing(sketch) => {
            let reach = sketch.reach.unwrap_or(size);
            Origin::Canvas(sketch.id, scale_in(reach, density).to_bits())
        }
    }
}

impl Origin {
    fn number(&self) -> u64 {
        FxBuildHasher.hash_one(self)
    }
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
        let form = if shown.is_shape() {
            Form::Coverage(shown.frame_in(frame, radii))
        } else {
            colors_of(shown, frame)
        };
        let shading = (!blurs.is_empty()).then(|| {
            let deviations = blurs.iter().map(|blur| blur / 2.0 * shown.density);
            Arc::new(Shading::new(shown.frame_in(frame, radii), deviations))
        });
        Self {
            origin: origin_of(&shown.source, [frame.w, frame.h], shown.density),
            form,
            shading,
        }
    }

    pub(super) fn covering(source: &ImageSource, size: [f32; 2], density: f32) -> Self {
        let [across, down] = size.map(|side| in_steps(side, density));
        Self {
            origin: origin_of(source, size, density),
            form: Form::Colors(Size::Covering(across, down)),
            shading: None,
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
            _ => None,
        }
    }

    pub(super) fn is_ready(&self, key: &ImageKey) -> bool {
        self.ready(key).is_some()
    }

    pub(super) fn state_of(&self, key: &ImageKey) -> ImageState {
        match self.entries.get(key).map(|entry| &entry.state) {
            Some(LoadState::Ready(_)) => ImageState::Shown,
            Some(LoadState::Failed | LoadState::Lost) => ImageState::Failed,
            Some(LoadState::Decoding(_)) | None => ImageState::Loading,
        }
    }

    pub(super) fn who_waits_for(&self, key: &ImageKey) -> &[usize] {
        self.entries.get(key).map_or(&[], |entry| &entry.waiting)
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

    pub(super) fn with_all_pixels_or(&self, scene: &Scene, wanted: ImageKey) -> ImageKey {
        let (Form::Colors(size), None) = (&wanted.form, &wanted.shading) else {
            return wanted;
        };
        let whole = self.whole.get(&wanted.origin.number());
        let has_all = |key: &&ImageKey| {
            let is_same = key.has_origin_of(&wanted);
            let entry = self.entries.get(*key).filter(|_| is_same);
            let image = entry.and_then(|entry| entry.image(scene));
            let own = image.map(|image| (image.width(), image.height()));
            own.is_some_and(|(width, height)| size.of(width, height) == (width, height))
        };
        whole.filter(has_all).cloned().unwrap_or(wanted)
    }

    pub(super) fn is_asked_for(&self, key: &ImageKey) -> bool {
        self.entries
            .get(key)
            .is_some_and(|entry| entry.asked.is_some())
    }

    pub(super) fn are_awaited(&self) -> bool {
        !self.requests.is_empty()
    }

    // By a worker, and not only awaited from a server.
    pub(super) fn is_any_decoding(&self) -> bool {
        self.entries.values().any(|image| {
            let asked = image.asked.as_ref();
            asked.is_none_or(Asked::is_answered) && matches!(image.state, LoadState::Decoding(_))
        })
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
            LoadState::Failed | LoadState::Lost => {
                self.entries.remove(key);
            }
            LoadState::Decoding(request) => {
                let request = *request;
                self.entries.remove(key);
                self.requests.remove(&request);
                if let Some(decoder) = &self.decoder {
                    decoder.cancel(request);
                }
            }
            LoadState::Ready(Texels::Image(id)) if matches!(key.origin, Origin::Canvas(..)) => {
                scene.images.remove(*id);
                self.entries.remove(key);
            }
            LoadState::Ready(_) => self.put_away(scene, key.clone()),
        }
    }

    fn put_away(&mut self, scene: &mut Scene, key: ImageKey) {
        let to_move = self.bytes_to_move(&key);
        let entry = self.entries.get_mut(&key).expect("an image");
        if let LoadState::Ready(texels) = &entry.state {
            let bytes = texels.bytes(scene) + to_move;
            if !entry.is_made_here {
                self.given_back.push(key.clone());
            }
            entry.place = Some(self.shelves.keep(key, bytes));
            self.keep_at_most(scene, MOST_KEPT);
        } else {
            self.entries.remove(&key);
        }
    }

    pub(super) fn load_ahead(
        &mut self,
        scene: &Scene,
        key: ImageKey,
        source: ImageSource,
        waker: Option<&Waker>,
    ) {
        let key = self.with_all_pixels_or(scene, key);
        if !self.entries.contains_key(&key) {
            let loaded = self.ask(&key, source, waker);
            self.entries.insert(key, CachedImage::new(loaded, 0));
        }
    }

    fn keep_at_most(&mut self, scene: &mut Scene, most: usize) {
        while let Some((key, bytes)) = self.shelves.kept.take_oldest_over(most) {
            let moves = self.moves(&key);
            match self.entries.get_mut(&key) {
                Some(entry) if !moves && entry.lend(scene) => {
                    entry.place = Some(self.shelves.lend(key, bytes));
                }
                _ => self.forget(scene, &key),
            }
        }
        while let Some(key) = self.shelves.take_oldest_lent() {
            self.forget(scene, &key);
        }
    }

    // Nobody can show again what the app gave once it has it no more.
    pub(super) fn forget_given_back(&mut self, scene: &mut Scene) {
        for key in std::mem::take(&mut self.given_back) {
            let entry = self.entries.get_mut(&key).filter(|entry| entry.users == 0);
            let is_held = |entry: &CachedImage| {
                let image = entry.image(scene);
                image.is_some_and(Image::is_held_elsewhere)
            };
            let Some(entry) = entry.filter(|entry| !is_held(entry)) else {
                continue;
            };
            if let Some(place) = entry.place.take() {
                self.shelves.take(place);
            }
            self.forget(scene, &key);
        }
    }

    fn forget(&mut self, scene: &mut Scene, key: &ImageKey) {
        self.moving.retain(|moving| !moving.is_of(key));
        let number = key.origin.number();
        if self.whole.get(&number) == Some(key) {
            self.whole.remove(&number);
        }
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
    fn new(loaded: Loaded, users: usize) -> Self {
        let Loaded {
            state,
            part,
            asked,
            is_made_here,
        } = loaded;
        Self {
            state,
            part,
            points: None,
            shades: Vec::new(),
            asked,
            is_made_here,
            place: None,
            users,
            waiting: Vec::new(),
        }
    }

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
        let mut image = CachedImage::new(self.load(scene, key, node), 1);
        if image.state.is_ready() {
            image.shades = shades_made_here(scene, key, &image.state);
        } else {
            image.waiting.push(node);
        }
        self.pictures.decoded.entries.insert(key.clone(), image);
    }

    pub(crate) fn drop_spares(&mut self, scene: &mut Scene) {
        self.forget_sketches(scene, |_| true);
        if let Some(text) = &mut self.labels.system {
            text.forget_drawn();
        }
        self.pictures.decoded.keep_at_most(scene, 0);
    }

    // Once in a flush: images that come one by one would take a pass each, until it gives up.
    pub(crate) fn take_decoded(&mut self, scene: &mut Scene, scale: f32) -> bool {
        if self.pictures.decoded.decoder.is_none() {
            return false;
        }
        let finished = self.pictures.decoded.take_finished();
        if finished.is_empty() {
            return false;
        }
        for decoded in finished {
            let images = &mut self.pictures.decoded;
            let Some(key) = images.requests.remove(&decoded.id) else {
                images.take_next_frame(decoded);
                continue;
            };
            let Some(entry) = images.entries.get_mut(&key) else {
                continue;
            };
            let asked = entry.asked.take();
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
                Err(_) if asked.as_ref().is_some_and(Asked::is_lost) => LoadState::Lost,
                Err(_) => LoadState::Failed,
            };
            if let Some(moves) = decoded.moves {
                Moving::begin(&mut images.moving, key.clone(), moves);
            }
            if decoded.is_whole && key.shading.is_none() {
                images.whole.insert(key.origin.number(), key.clone());
            }
            if entry.users == 0 {
                images.put_away(scene, key);
                continue;
            }
            if matches!(entry.state, LoadState::Lost) {
                network::follow();
                if asked.is_some_and(|asked| asked.network_changed) {
                    images.fetch_again(&key, self.waker.as_ref());
                    continue;
                }
            }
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

pub(crate) fn is_any_awaited() -> bool {
    read(|host| host.pictures.are_awaited())
}

pub(crate) fn is_any_decoding() -> bool {
    read(|host| host.pictures.decoded.is_any_decoding())
}

#[cfg(test)]
fn count(is_it: impl Fn(&CachedImage) -> bool) -> usize {
    read(|host| {
        let images = host.pictures.decoded.entries.values();
        images.filter(|image| is_it(image)).count()
    })
}

#[cfg(test)]
pub(crate) fn images_in_use() -> usize {
    count(|image| image.users > 0)
}

#[cfg(test)]
pub(crate) fn images_done() -> usize {
    count(|image| !matches!(image.state, LoadState::Decoding(_)))
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicBool, Ordering};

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
            let image = LoadState::Ready(Texels::Image(self.scene.images.insert(image)));
            let image = Loaded {
                is_made_here,
                ..image.into()
            };
            let key = ImageKey {
                origin: Origin::Url(name.into()),
                form: Form::Colors(Size::Whole),
                shading: None,
            };
            let image = CachedImage::new(image, 1);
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
