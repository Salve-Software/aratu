//! Compares a scene with a mirror built only from its messages.

use std::time::{Duration, Instant};

use aratu_render::{ChangeTracker, SceneChanges, SceneMirror, StoreChange, SyncStats, Viewport};
use aratu_scene::{
    Atlas, GlyphStyle, Image, ImageStyle, Layer, LayerId, LazyStore, NativeViewFrame, PAGE_SLOTS,
    PictureRun, Placement, QuadStyle, Rect, Rgba, Scene, ScrollView, TexelRegion, Track,
};
use bytemuck::Pod;

const RED: QuadStyle = QuadStyle::fill(Rgba::rgb(255, 0, 0));
const BLUE: QuadStyle = QuadStyle::fill(Rgba::rgb(0, 0, 255));
const UNTOLD: f32 = -7.0;
const PAGE_BYTES: u64 = 16 * PAGE_SLOTS as u64;
const VIEWPORT: Viewport = Viewport {
    width: 100,
    height: 200,
    scale: 1.0,
};

#[derive(Default)]
struct Columns<S> {
    slots: usize,
    rects: Vec<Rect>,
    styles: Vec<S>,
}

impl<S: Pod + PartialEq + std::fmt::Debug> Columns<S> {
    fn take(&mut self, change: &StoreChange<S>) {
        if let Some(room) = change.room {
            self.rects = vec![Rect::new(UNTOLD, UNTOLD, UNTOLD, UNTOLD); room as usize];
            self.styles = vec![S::zeroed(); room as usize];
        }
        self.slots = change.slots as usize;
        assert!(self.slots <= self.rects.len() || self.slots == 0, "room");
        for update in change.runs() {
            let slots = update.run.slots.clone();
            if update.run.rects {
                self.rects[slots.clone()].copy_from_slice(update.rects);
            }
            if update.run.styles {
                self.styles[slots].copy_from_slice(update.styles);
            }
        }
    }

    fn check(&self, (rects, styles): (&[Rect], &[S]), what: &str) {
        assert_eq!(&self.rects[..self.slots], rects, "{what}: places");
        for (slot, rect) in rects.iter().enumerate() {
            if *rect != Rect::default() {
                assert_eq!(self.styles[slot], styles[slot], "{what}, slot {slot}");
            }
        }
    }
}

#[derive(Default)]
struct MirrorLayer {
    place: Placement,
    track: Option<Track>,
    quads: Columns<QuadStyle>,
    pictures: Columns<ImageStyle>,
    glyphs: Columns<GlyphStyle>,
    native_view: Option<NativeViewFrame>,
    shown: Vec<PictureRun>,
}

#[derive(Default)]
struct Mirror {
    order: Vec<u32>,
    layers: Vec<MirrorLayer>,
    images: Vec<Option<Image>>,
    atlas: ((u32, u32), Vec<u8>),
}

impl Mirror {
    fn take(&mut self, changes: &mut SceneChanges) {
        self.order = changes.order().to_vec();
        for change in changes.layers() {
            if change.index >= self.layers.len() {
                self.layers.resize_with(change.index + 1, Default::default);
            }
            let layer = &mut self.layers[change.index];
            layer.place = change.place;
            layer.track = change.track.cloned();
            layer.quads.take(&change.quads);
            layer.pictures.take(&change.pictures);
            layer.glyphs.take(&change.glyphs);
            layer.native_view = change.native_view;
            if let Some(shown) = change.shown {
                layer.shown = shown.to_vec();
            }
            for update in change.quads.runs() {
                let lengths = (update.rects.len(), update.styles.len());
                assert_eq!(lengths, (update.run.slots.len(), update.run.slots.len()));
            }
        }
        for slot in changes.removed_images() {
            self.images[*slot as usize] = None;
        }
        for (slot, image) in changes.images() {
            let at = *slot as usize;
            if at >= self.images.len() {
                self.images.resize(at + 1, None);
            }
            let before = self.images[at].replace(image.clone());
            assert!(before.is_none(), "slot {slot} is sent once");
        }
        for change in changes.image_changes() {
            let image = self.images[change.slot as usize].as_mut();
            let rows = change.rows.chunks_exact(change.region.width as usize * 4);
            assert!(image.expect("it was sent").write(change.region, rows));
        }
        if let Some(part) = changes.atlas() {
            let (width, height) = part.size;
            if part.fresh {
                self.atlas = (part.size, vec![0; (width * height) as usize]);
            }
            assert_eq!(self.atlas.0, part.size);
            let region = part.region;
            for (y, row) in (region.y..).zip(part.texels.rows(region)) {
                let first = (y * width + region.x) as usize;
                self.atlas.1[first..first + row.len()].copy_from_slice(row);
            }
        }
        changes.clear();
    }

    fn check(&self, scene: &Scene, what: &str) {
        let order: Vec<_> = scene.order().iter().map(|id| id.index() as u32).collect();
        assert_eq!(self.order, order, "{what}: the order");
        for index in order {
            let what = format!("{what}, layer {index}");
            let (mirror, layer) = (
                &self.layers[index as usize],
                &scene.layers()[index as usize],
            );
            assert_eq!(mirror.place, layer.placement(), "{what}");
            assert_eq!(mirror.native_view, layer.native_view(), "{what}");
            assert_eq!(mirror.track.is_some(), layer.track().is_some(), "{what}");
            let Layer {
                quads,
                pictures,
                glyphs,
                ..
            } = layer;
            mirror.quads.check((quads.rects(), quads.styles()), &what);
            mirror
                .pictures
                .check((pictures.rects(), pictures.styles()), &what);
            mirror
                .glyphs
                .check((glyphs.rects(), glyphs.styles()), &what);
            let mut shown = Vec::new();
            pictures.runs(&mut shown);
            assert_eq!(mirror.shown, shown, "{what}: the runs of pictures");
            for run in shown {
                let image = scene.images.slot(run.image).map(|(_, image)| image);
                let sent = self.images.get(run.image as usize);
                assert_eq!(sent.and_then(Option::as_ref), image, "{what}");
            }
        }
        let (across, used) = (scene.atlas.size().0, scene.atlas.used_height());
        if used > 0 {
            assert_eq!(self.atlas.0, scene.atlas.size(), "{what}");
            for (y, sent) in (0..used).zip(self.atlas.1.chunks_exact(across as usize)) {
                let row = scene.atlas.texels().row([0, y], across);
                assert!(sent == row, "{what}: glyphs");
            }
        }
    }
}

struct Random(u32);

impl Random {
    fn below(&mut self, end: u32) -> u32 {
        self.0 = self.0.wrapping_mul(1_103_515_245).wrapping_add(12_345);
        (self.0 >> 16) % end
    }

    fn rect(&mut self) -> Rect {
        let [x, y, w, h] = [(); 4].map(|()| self.below(100) as f32);
        Rect::new(x, y, w, h)
    }

    fn pick<T: Copy>(&mut self, from: &[T]) -> Option<T> {
        let many = from.len() as u32;
        (many > 0).then(|| from[self.below(many) as usize])
    }

    fn change<S: Copy + Default + PartialEq>(
        &mut self,
        store: &mut LazyStore<S>,
        ids: &mut Vec<aratu_scene::SlotId<S>>,
        mut style: impl FnMut(&mut Self) -> S,
    ) {
        for _ in 0..1 << self.below(8) {
            let rect = self.rect();
            match (self.below(6), self.pick(ids)) {
                (0..=2, _) | (_, None) => {
                    let style = style(self);
                    ids.push(store.insert(rect, style));
                }
                (3, Some(id)) => {
                    store.remove(id);
                    ids.retain(|other| *other != id);
                }
                (4, Some(id)) => assert!(store.set_rect(id, rect)),
                (_, Some(id)) => {
                    let style = style(self);
                    assert!(store.set_style(id, style));
                }
            }
        }
    }
}

type Ids = (
    LayerId,
    Vec<aratu_scene::QuadId>,
    Vec<aratu_scene::PictureId>,
    Vec<aratu_scene::GlyphId>,
);

fn change_at_random(
    scene: &mut Scene,
    layers: &mut Vec<Ids>,
    images: &mut Vec<aratu_scene::ImageId>,
    random: &mut Random,
) {
    let many = layers.len() as u32;
    let at = random.below(many.max(1)) as usize;
    match random.below(19) {
        0 | 1 if many < 9 => {
            let below = random.pick(scene.order());
            let id = scene.insert_layer(below);
            layers.push((id, Vec::new(), Vec::new(), Vec::new()));
        }
        2 if many > 3 => scene.remove_layer(layers.swap_remove(at).0),
        3 => {
            let texels = [random.below(256) as u8; 3 * 2 * 4];
            let image = Image::new(3, 2, texels).expect("four bytes a texel");
            images.push(scene.images.insert(image));
        }
        17 | 18 if !images.is_empty() => {
            let image = random.pick(images).expect("an image");
            let [x, y] = [random.below(3), random.below(2)];
            let (width, height) = (1 + random.below(3 - x), 1 + random.below(2 - y));
            let region = TexelRegion {
                x,
                y,
                width,
                height,
            };
            let row = [random.below(256) as u8; 3 * 4];
            let row = &row[..width as usize * 4];
            assert!(scene.images.update(image, region, [row; 2]));
        }
        4 if images.len() > 3 => {
            let gone = images.swap_remove(random.below(images.len() as u32) as usize);
            for (id, _, pictures, _) in layers {
                let store = &mut scene[*id].pictures;
                pictures.retain(|id| {
                    let shows = store
                        .style(*id)
                        .is_some_and(|style| style.image() == gone.slot());
                    shows.then(|| store.remove(*id)).is_none()
                });
            }
            scene.images.remove(gone);
        }
        5 | 6 => {
            let (width, height) = (1 + random.below(40), 1 + random.below(20));
            let value = random.below(256) as u8;
            let region = scene.atlas.allocate(width, height).or_else(|| {
                scene.make_room([width, height], [])?;
                scene.atlas.allocate(width, height)
            });
            let region = region.expect("room in the atlas");
            let texels = vec![value; (width * height) as usize];
            scene.atlas.write(region, &texels);
            if let Some((id, _, _, glyphs)) = layers.get_mut(at) {
                let [x, y, w, h] = region;
                let style = GlyphStyle::new(x, y, w, h, Rgba::BLACK);
                glyphs.push(scene[*id].glyphs.insert(random.rect(), style));
            }
        }
        _ if many == 0 || images.is_empty() => {}
        7 => scene[layers[at].0].set_offset([random.below(9) as f32, 0.0]),
        8 => scene[layers[at].0].set_opacity(random.below(2) as f32),
        16 => {
            let (id, quads, ..) = &layers[at];
            let place = random.pick(quads).map(|place| (random.below(3), place));
            scene[*id].set_native_view(place);
        }
        9 => {
            let place = Placement {
                opacity: 0.5,
                ..Placement::default()
            };
            let far = Instant::now() + Duration::from_secs(1_000);
            let track = Track::new(far, Duration::from_secs(1), vec![place; 2]);
            scene.play_track(layers[at].0, track);
        }
        10..=12 => {
            let (id, quads, ..) = &mut layers[at];
            let style = |random: &mut Random| [RED, BLUE][random.below(2) as usize];
            random.change(&mut scene[*id].quads, quads, style);
        }
        _ => {
            let (id, _, pictures, _) = &mut layers[at];
            let shown: Vec<u32> = images.iter().map(|image| image.slot()).collect();
            let style = |random: &mut Random| {
                ImageStyle::new(random.pick(&shown).expect("an image"), [0, 0, 1, 1])
            };
            random.change(&mut scene[*id].pictures, pictures, style);
        }
    }
}

#[test]
fn what_is_told_bit_by_bit_adds_up_to_the_scene() {
    for seed in 1..=60 {
        let mut random = Random(seed);
        let (mut scene, mut layers, mut images) = (Scene::new(), Vec::new(), Vec::new());
        scene.atlas = Atlas::new(64, 32);
        let (mut tracker, mut changes) = (ChangeTracker::default(), SceneChanges::default());
        let mut mirror = Mirror::default();
        for round in 0..120 {
            for _ in 0..random.below(6) {
                change_at_random(&mut scene, &mut layers, &mut images, &mut random);
            }
            tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
            assert!(!scene.is_dirty(), "seed {seed}, round {round}");
            if random.below(3) > 0 {
                mirror.take(&mut changes);
                mirror.check(&scene, &format!("seed {seed}, round {round}"));
            }
        }
    }
}

fn thousand() -> (Scene, Vec<aratu_scene::QuadId>, ChangeTracker, SceneChanges) {
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let place = |at: usize| Rect::new(at as f32, 0.0, 1.0, 1.0);
    let ids = (0..1_000).map(|at| scene[layer].quads.insert(place(at), RED));
    let ids = ids.collect();
    let (mut tracker, mut changes) = (ChangeTracker::default(), SceneChanges::default());
    tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    changes.clear();
    (scene, ids, tracker, changes)
}

#[test]
fn a_change_is_told_as_a_page_of_its_column() {
    let (mut scene, ids, mut tracker, mut changes) = thousand();
    let layer = scene.order()[0];
    scene[layer].quads.set_position(ids[500], 0.0, 7.0);
    let stats = tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);

    let page = SyncStats {
        bytes: PAGE_BYTES,
        writes: 1,
    };
    assert_eq!(stats, page);
    let layers: Vec<_> = changes.layers().collect();
    assert_eq!(layers.len(), 1);
    assert_eq!((layers[0].quads.slots, layers[0].quads.room), (1_000, None));
    let runs: Vec<_> = layers[0]
        .quads
        .runs()
        .map(|update| update.run.clone())
        .collect();
    assert_eq!(runs.len(), 1);
    assert_eq!((runs[0].slots.clone(), runs[0].rects), (448..512, true));
    assert!(!runs[0].styles, "a move leaves the looks alone");
}

#[test]
fn nothing_new_is_told_in_no_bytes() {
    let (mut scene, _, mut tracker, mut changes) = thousand();
    let stats = tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    assert_eq!(stats, SyncStats::default());
    assert_eq!(changes.layers().count(), 0);
    assert_eq!(changes.order(), [0]);
    assert_eq!(changes.viewport(), Some(VIEWPORT));
}

#[test]
fn a_layer_that_moves_is_told_by_its_place_alone() {
    let (mut scene, _, mut tracker, mut changes) = thousand();
    let layer = scene.order()[0];
    scene[layer].set_offset([0.0, -40.0]);
    let stats = tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    assert_eq!(stats, SyncStats::default());
    let places: Vec<_> = changes.layers().map(|layer| layer.place.offset).collect();
    assert_eq!(places, [[0.0, -40.0]]);
}

#[test]
fn what_nobody_took_costs_its_own_pages_again_and_no_more() {
    let (mut scene, ids, mut tracker, mut changes) = thousand();
    let layer = scene.order()[0];
    scene[layer].quads.set_position(ids[0], 0.0, 7.0);
    tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    scene[layer].quads.set_style(ids[999], BLUE);
    let stats = tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    let last = 16 * (1_000 % PAGE_SLOTS as u64);
    assert_eq!(stats.bytes, PAGE_BYTES + last);
    scene[layer].quads.set_position(ids[1], 0.0, 7.0);
    let stats = tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    assert_eq!(stats.bytes, PAGE_BYTES + last, "the page is sent once");
}

#[test]
fn an_image_is_told_the_first_time_it_shows_and_not_copied() {
    let mut scene = Scene::new();
    let layer = scene.push_layer();
    let image = Image::new(2, 2, [9; 16]).expect("four texels");
    let pixels = image.pixels().as_ptr();
    let id = scene.images.insert(image);
    let (mut tracker, mut changes) = (ChangeTracker::default(), SceneChanges::default());
    tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    assert_eq!(changes.images().len(), 0, "nothing shows it yet");
    changes.clear();

    let style = ImageStyle::new(id.slot(), [0, 0, 2, 2]);
    for x in [0.0, 5.0] {
        let rect = Rect::new(x, 0.0, 2.0, 2.0);
        scene[layer].pictures.insert(rect, style);
        tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    }
    let told_images: Vec<_> = (changes.images().iter())
        .map(|(slot, image)| (*slot, image.pixels().as_ptr()))
        .collect();
    assert_eq!(told_images, [(id.slot(), pixels)]);
    changes.clear();

    scene.images.remove(id);
    tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    assert_eq!(changes.removed_images(), [id.slot()]);
}

#[test]
fn a_renderer_that_lost_everything_is_told_everything() {
    let (mut scene, ids, _, mut changes) = thousand();
    let layer = scene.order()[0];
    scene[layer].quads.remove(ids[3]);
    let mut mirror = Mirror::default();
    ChangeTracker::default().collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    mirror.take(&mut changes);
    mirror.check(&scene, "sent again");
}

#[test]
fn what_stayed_since_a_copy_is_not_told_again() {
    let mut scene = Scene::new();
    let image = Image::new(8, 8, vec![9; 256]).expect("a valid size");
    let image = scene.images.insert(image);
    let (still, changing) = (scene.push_layer(), scene.push_layer());
    let box_of = |at: f32| Rect::new(at, 0.0, 8.0, 8.0);
    let picture = ImageStyle::new(image.slot(), [0, 0, 8, 8]);
    scene[still].pictures.insert(box_of(0.0), picture);
    scene[still].quads.insert(box_of(10.0), RED);
    let quad = scene[changing].quads.insert(box_of(20.0), RED);
    scene.atlas = Atlas::new(64, 64);
    let letter = scene.atlas.allocate(4, 4).expect("room");
    scene.atlas.write(letter, &[255; 16]);

    let mut tracker = ChangeTracker::default();
    let (mut changes, mut mirror) = (SceneChanges::default(), SceneMirror::default());
    tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    mirror.apply(&changes, |_, _| ());
    let copy = mirror.clone();
    changes.clear();
    scene[changing].quads.set_style(quad, BLUE);
    scene[still].set_offset([0.0, 5.0]);
    tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    mirror.apply(&changes, |_, _| ());

    let message = mirror.changes_since(&copy);
    assert!(message.images().is_empty() && message.atlas().is_none());
    let told: Vec<_> = message.layers().collect();
    assert_eq!(told[0].place.offset, [0.0, 5.0]);
    assert!(told[0].quads.is_nothing(1) && told[0].pictures.is_nothing(1));
    assert!(told[0].shown.is_none());
    assert_eq!(told[1].quads.runs().count(), 1);
}

#[test]
fn each_message_tells_which_scroll_view_takes_a_layer_along() {
    let mut scene = Scene::new();
    let (base, row) = (scene.push_layer(), scene.push_layer());
    let view = Some(ScrollView {
        base,
        scrolls: [true, false],
    });
    scene.set_scroll_view(row, view);
    let mut tracker = ChangeTracker::default();
    let (mut changes, mut mirror) = (SceneChanges::default(), SceneMirror::default());
    tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    mirror.apply(&changes, |_, _| ());
    let views = |mirror: &SceneMirror| [0, 1].map(|index| mirror.layer(index).scroll_view);
    assert_eq!(views(&mirror), [None, view]);
    let mut late = SceneMirror::default();
    late.apply(&mirror.whole(), |_, _| ());
    assert_eq!(views(&late), [None, view]);

    changes.clear();
    scene.set_scroll_view(row, None);
    tracker.collect(&mut scene, VIEWPORT, Instant::now(), &mut changes);
    mirror.apply(&changes, |_, _| ());
    assert_eq!(views(&mirror), [None, None]);
}
