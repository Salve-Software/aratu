use std::ptr::NonNull;
use std::rc::Rc;
use std::time::Instant;

use aratu_render::{FrameStart, SyncStats, WindowRenderer};
use aratu_scene::{
    Image, ImageStyle, Images, Placement, QuadKind, QuadStyle, Rect, Rgba, Scene, Track, Transform,
};
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CFType, CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::{CALayer, CATransaction, CATransform3D};
use raw_window_handle::RawWindowHandle;

use crate::boxes::{self, Colors};
use crate::gpu::Error;
use crate::guests::TestBackend;
use crate::host::host_layer;
use crate::pages::Pages;
use crate::runs::Runs;
use crate::slide;
use crate::surface::bgra_surface;
use crate::tracks::{self, Timing};

const ORIGIN: CGPoint = CGPoint { x: 0.0, y: 0.0 };
const GROUP: usize = 16;

fn node(parent: &CALayer) -> Retained<CALayer> {
    let node = CALayer::new();
    node.setAnchorPoint(ORIGIN);
    parent.addSublayer(&node);
    node
}

fn position(node: &CALayer, rect: Rect) {
    node.setPosition(CGPoint {
        x: f64::from(rect.x),
        y: f64::from(rect.y),
    });
}

fn sized(rect: Rect) -> CGRect {
    CGRect {
        origin: ORIGIN,
        size: CGSize {
            width: f64::from(rect.w),
            height: f64::from(rect.h),
        },
    }
}

fn place(node: &CALayer, rect: Rect) {
    node.setHidden(rect.w <= 0.0 || rect.h <= 0.0);
    position(node, rect);
    node.setBounds(sized(rect));
}

/// A box as much larger as its layer is stretched, but for one of a slot that is free.
fn larger(rect: Rect, [wider, taller]: [f32; 2]) -> Rect {
    let (w, h) = ((rect.w + wider).max(0.0), (rect.h + taller).max(0.0));
    match rect.w.max(rect.h) > 0.0 {
        true => Rect { w, h, ..rect },
        false => rect,
    }
}

/// `CALayer`s that show what is in the slots of a `Store`, and what each shows now.
pub(crate) struct Nodes<S> {
    parent: Retained<CALayer>,
    group: usize,
    groups: Vec<Retained<CALayer>>,
    nodes: Vec<Retained<CALayer>>,
    shown: Vec<(Rect, Option<S>)>,
    pub(crate) risen: f32,
}

impl<S: Copy + PartialEq> Nodes<S> {
    /// A node for each slot, in groups, so that a change rebuilds a short sibling list.
    fn by_slot(container: &CALayer) -> Self {
        Self::grouped(container, GROUP)
    }

    /// Nodes side by side, for whatever slot: each has to be told how high it is.
    pub(crate) fn loose(container: &CALayer) -> Self {
        Self::grouped(container, usize::MAX)
    }

    fn grouped(container: &CALayer, group: usize) -> Self {
        Self {
            parent: node(container),
            group,
            groups: Vec::new(),
            nodes: Vec::new(),
            shown: Vec::new(),
            risen: 0.0,
        }
    }

    /// Hides the nodes past `slots`, as they are: a store that was emptied no longer has them.
    fn trim(&mut self, slots: usize) {
        for slot in slots..self.nodes.len() {
            if self.shown[slot].0 != Rect::default() {
                self.nodes[slot].setHidden(true);
                self.shown[slot].0 = Rect::default();
            }
        }
    }

    pub(crate) fn len(&self) -> usize {
        self.nodes.len()
    }

    pub(crate) fn node(&self, slot: usize) -> &CALayer {
        &self.nodes[slot]
    }

    pub(crate) fn shown(&self, slot: usize) -> Option<S> {
        self.shown[slot].1
    }

    pub(crate) fn set_shown(&mut self, slot: usize, shown: Option<S>) {
        self.shown[slot].1 = shown;
    }

    pub(crate) fn is_hidden(&self, slot: usize) -> bool {
        self.shown[slot].0 == Rect::default()
    }

    /// Lets go of what a node holds, which it would keep in memory even hidden.
    pub(crate) fn clear(&mut self, slot: usize) {
        // SAFETY: clearing the contents is always allowed.
        unsafe { self.nodes[slot].setContents(None) };
    }

    pub(crate) fn place(&mut self, slot: usize, rect: Rect, stats: &mut SyncStats) {
        let before = self.shown[slot].0;
        if before == rect {
            return;
        }
        if rect.w <= 0.0 || rect.h <= 0.0 {
            self.nodes[slot].setHidden(true);
        } else if before.w == rect.w && before.h == rect.h {
            position(&self.nodes[slot], rect);
        } else {
            place(&self.nodes[slot], rect);
        }
        match before.w > 0.0 && before.h > 0.0 {
            true => slide::moved(&self.nodes[slot], before, rect),
            false => slide::appeared(&self.nodes[slot], self.risen),
        }
        self.shown[slot].0 = rect;
        stats.add(0);
    }

    pub(crate) fn grow(&mut self, slots: usize) {
        while self.nodes.len() < slots {
            let at = self.nodes.len() / self.group;
            if at == self.groups.len() {
                self.groups.push(node(&self.parent));
            }
            let node = node(&self.groups[at]);
            node.setHidden(true);
            self.nodes.push(node);
            self.shown.push((Rect::default(), None));
        }
    }
}

impl<S: Copy + PartialEq> Nodes<S> {
    /// Has the compositor stretch the nodes along a track by itself, or leaves them as they are.
    fn stretch_along(
        &self,
        rects: &[Rect],
        along: Option<(&Track, Timing)>,
        follow: impl Fn(&CALayer, &S, &[Rect], Timing),
    ) {
        for (slot, node) in self.nodes.iter().enumerate() {
            let (shown, style) = &self.shown[slot];
            let rect = rects.get(slot).copied().unwrap_or_default();
            let (Some((track, timing)), Some(style), true) =
                (along, style, rect.w.max(rect.h) > 0.0)
            else {
                tracks::stop(node);
                node.setHidden(shown.w <= 0.0 || shown.h <= 0.0);
                continue;
            };
            let places = track.places().iter();
            let sizes: Vec<Rect> = places.map(|place| larger(rect, place.stretch)).collect();
            let bounds: Vec<CGRect> = sizes.iter().map(|size| sized(*size)).collect();
            node.setHidden(false);
            tracks::play_bounds(node, &bounds, timing);
            follow(node, style, &sizes, timing);
        }
    }
}

impl Nodes<QuadStyle> {
    /// Gives a quad's node its place, and what it shows by its size.
    fn place_box(&mut self, slot: usize, rect: Rect, stats: &mut SyncStats) {
        let (before, style) = self.shown[slot];
        self.place(slot, rect, stats);
        if let Some(style) = style
            && (before.w, before.h) != (rect.w, rect.h)
        {
            boxes::resize(&self.nodes[slot], &style, before, rect);
        }
    }

    fn dress(&mut self, slot: usize, style: QuadStyle, colors: &mut Colors) {
        let (rect, was) = self.shown[slot];
        let kind = |style: &QuadStyle| matches!(style.kind(), QuadKind::Gradient { .. });
        if kind(&style) && !was.as_ref().is_some_and(kind) {
            self.take_gradient(slot);
        }
        boxes::dress(&self.nodes[slot], was, &style, rect, colors);
        self.shown[slot].1 = Some(style);
    }

    /// Puts a node that shows gradients in the place of one that may not.
    fn take_gradient(&mut self, slot: usize) {
        let gradient = boxes::gradient();
        gradient.setAnchorPoint(ORIGIN);
        place(&gradient, self.shown[slot].0);
        let old = std::mem::replace(&mut self.nodes[slot], gradient);
        let group = &self.groups[slot / self.group];
        // SAFETY: the old node is in the group its slot put it in, and the new one in none.
        unsafe { group.replaceSublayer_with(&old, &self.nodes[slot]) };
    }
}

impl Nodes<ImageStyle> {
    /// Gives a picture's node its place, and the radius that fits its size.
    fn place_picture(&mut self, slot: usize, rect: Rect, stats: &mut SyncStats) {
        let (before, style) = self.shown[slot];
        self.place(slot, rect, stats);
        if let Some(style) = style {
            boxes::round_again(&self.nodes[slot], style.corner_radius(), before, rect);
        }
    }
}

struct Group {
    clipper: Option<Retained<CALayer>>,
    clip: Rect,
    container: Retained<CALayer>,
    quads: Nodes<QuadStyle>,
    pictures: Nodes<ImageStyle>,
    runs: Runs,
    opacity: f32,
    stretch: [f32; 2],
    stretching: bool,
    placed: Placed,
    stale: bool,
    follows: bool,
}

impl Group {
    /// The node the group stacks and fades by: its clipper once it has one.
    fn top(&self) -> &CALayer {
        self.clipper.as_deref().unwrap_or(&self.container)
    }
}

/// Puts `container` in a new clipper that takes its place, stacking and fading as it did.
fn enclose(root: &CALayer, container: &CALayer) -> Retained<CALayer> {
    let clipper = node(root);
    clipper.setZPosition(container.zPosition());
    clipper.setOpacity(container.opacity());
    container.setZPosition(0.0);
    container.setOpacity(1.0);
    clipper.addSublayer(container);
    clipper
}

/// Where a group's container sits, by its position alone or by its transform alone.
#[derive(Clone, Copy, PartialEq)]
pub(crate) struct Placed {
    pub(crate) position: [f32; 2],
    pub(crate) transform: Transform,
}

impl Placed {
    const ORIGIN: Self = Self {
        position: [0.0, 0.0],
        transform: Transform::IDENTITY,
    };

    /// Where what is `from` the corner of a layer goes, which for its container is nowhere.
    pub(crate) fn of(place: &Placement, from: [f32; 2]) -> Self {
        let clip = place.clip.unwrap_or_default();
        let transform = place.transform;
        let [x, y] = [0, 1].map(|side| place.offset[side] + from[side]);
        let [x, y] = transform.apply([x, y]);
        let corner = [x - clip.x, y - clip.y];
        match transform.is_identity() {
            true => Self {
                position: corner,
                transform: Transform::IDENTITY,
            },
            false => Self {
                position: [0.0, 0.0],
                transform: Transform {
                    matrix: transform.matrix,
                    translate: corner,
                },
            },
        }
    }
}

/// Has the compositor take a group, or what is `from` its corner, along a track by itself, or leaves
/// it where it is.
pub(crate) fn follow(
    container: &CALayer,
    clipper: Option<&CALayer>,
    track: Option<&Track>,
    scale: f32,
    from: [f32; 2],
) {
    let track = track.filter(|track| Instant::now() < track.end());
    let Some(track) = track else {
        tracks::stop(container);
        if let Some(clipper) = clipper {
            tracks::stop(clipper);
        }
        return;
    };
    let timing = Timing::of(track, scale);
    let places = track.places();
    let placed = places.iter().map(|place| Placed::of(place, from));
    let placed: Vec<Placed> = placed.collect();
    let point = |[x, y]: [f32; 2]| CGPoint {
        x: f64::from(x),
        y: f64::from(y),
    };
    let positions: Vec<CGPoint> = placed.iter().map(|at| point(at.position)).collect();
    let transforms: Vec<CATransform3D> = placed.iter().map(|at| flat(at.transform)).collect();
    let opacities: Vec<f32> = places.iter().map(|place| place.opacity).collect();
    tracks::play_positions(container, &positions, timing);
    tracks::play_transforms(container, &transforms, timing);
    tracks::play_opacities(clipper.unwrap_or(container), &opacities, timing);
    if let Some(clipper) = clipper {
        let clips: Vec<Rect> = places
            .iter()
            .map(|place| place.clip.unwrap_or_default())
            .collect();
        let corners: Vec<CGPoint> = clips.iter().map(|clip| point([clip.x, clip.y])).collect();
        let bounds: Vec<CGRect> = clips.iter().map(|clip| sized(*clip)).collect();
        tracks::play_positions(clipper, &corners, timing);
        tracks::play_bounds(clipper, &bounds, timing);
    }
}

/// `transform` as the compositor animates it.
fn flat(transform: Transform) -> CATransform3D {
    let CGAffineTransform { a, b, c, d, tx, ty } = turn(transform);
    CATransform3D {
        m11: a,
        m12: b,
        m13: 0.0,
        m14: 0.0,
        m21: c,
        m22: d,
        m23: 0.0,
        m24: 0.0,
        m31: 0.0,
        m32: 0.0,
        m33: 1.0,
        m34: 0.0,
        m41: tx,
        m42: ty,
        m43: 0.0,
        m44: 1.0,
    }
}

/// `transform` for a layer whose anchor point is its origin.
pub(crate) fn turn(transform: Transform) -> CGAffineTransform {
    let [a, b, c, d] = transform.matrix.map(f64::from);
    let [tx, ty] = transform.translate.map(f64::from);
    CGAffineTransform { a, b, c, d, tx, ty }
}

/// An image's pixels as BGRA in a surface the compositor shows, for the generation of its slot.
struct Picture {
    generation: u32,
    surface: CFRetained<IOSurfaceRef>,
    size: (u32, u32),
}

impl Picture {
    fn new(generation: u32, image: &Image) -> Option<Self> {
        let (width, height) = (image.width(), image.height());
        let surface = bgra_surface(width, height)?;
        let options = IOSurfaceLockOptions::empty();
        // SAFETY: a null seed is allowed.
        if unsafe { surface.lock(options, std::ptr::null_mut()) } != 0 {
            return None;
        }
        let stride = surface.bytes_per_row();
        let base: NonNull<u8> = surface.base_address().cast();
        for (row, texels) in image.pixels().chunks_exact(width as usize * 4).enumerate() {
            // SAFETY: while locked, the surface maps `height` rows of `stride` bytes at `base`,
            // each at least `width` texels of four bytes.
            let line = unsafe {
                std::slice::from_raw_parts_mut(base.as_ptr().add(row * stride), texels.len())
            };
            for (to, from) in line.chunks_exact_mut(4).zip(texels.chunks_exact(4)) {
                to.copy_from_slice(&[from[2], from[1], from[0], from[3]]);
            }
        }
        // SAFETY: the surface was locked above with these same options.
        unsafe { surface.unlock(options, std::ptr::null_mut()) };
        Some(Self {
            generation,
            surface,
            size: (width, height),
        })
    }

    /// Shows a part of the image, half a texel in from its other parts, which filtering would mix.
    fn show(&self, node: &CALayer, style: &ImageStyle) {
        let object: &CFType = &self.surface;
        // SAFETY: an `IOSurface` is one of the object types a layer accepts as its contents.
        unsafe { node.setContents(Some(object.as_ref())) };
        let [x, y, width, height] = style.source.map(f64::from);
        let (across, down) = (f64::from(self.size.0), f64::from(self.size.1));
        let inset = |start: f64, length: f64, total: f64| {
            let low = if start > 0.0 { 0.5 } else { 0.0 };
            let high = if start + length < total { 0.5 } else { 0.0 };
            let length = (length - low - high).max(0.0);
            ((start + low) / total, length / total)
        };
        let (left, wide) = inset(x, width, across);
        let (top, tall) = inset(y, height, down);
        node.setContentsRect(CGRect {
            origin: CGPoint { x: left, y: top },
            size: CGSize {
                width: wide,
                height: tall,
            },
        });
    }
}

/// What a picture node shows: its image's surface, or nothing once the image left the scene.
fn show_picture(
    node: &CALayer,
    (rect, was): (Rect, Option<ImageStyle>),
    style: &ImageStyle,
    images: &Images,
    pictures: &mut Vec<Option<Picture>>,
) {
    let slot = style.image as usize;
    let current = images.slot(style.image);
    let stale = pictures
        .get(slot)
        .and_then(Option::as_ref)
        .map(|picture| picture.generation)
        != current.map(|(generation, _)| generation);
    if stale {
        if slot >= pictures.len() {
            pictures.resize_with(slot + 1, || None);
        }
        pictures[slot] = current.and_then(|(generation, image)| Picture::new(generation, image));
    }
    match &pictures[slot] {
        Some(picture) => picture.show(node, style),
        // SAFETY: clearing the contents is always allowed.
        None => unsafe { node.setContents(None) },
    }
    let corners = was.unwrap_or_default().rounded();
    boxes::round(node, style.corner_radius(), corners, style.rounded(), rect);
    node.setMasksToBounds(style.corner_radius() > 0.0);
}

/// The scene as `CALayer`s, a node per quad, picture and run, drawn by the system compositor.
pub struct LayerTree {
    root: Retained<CALayer>,
    stage: Option<Rc<TestBackend>>,
    groups: Vec<Group>,
    order: Vec<usize>,
    colors: Colors,
    pages: Pages,
    pictures: Vec<Option<Picture>>,
    removals: u64,
    generation: u32,
    reveal: bool,
}

impl Default for LayerTree {
    fn default() -> Self {
        Self::new()
    }
}

impl LayerTree {
    /// A tree of its own, that shows nothing of the app's.
    pub fn new() -> Self {
        let root = CALayer::new();
        root.setAnchorPoint(ORIGIN);
        Self::from_root(root, None)
    }

    /// The tree of a stage, with the app's views among its layers.
    pub fn on(stage: Rc<TestBackend>) -> Self {
        Self::from_root(stage.layer(), Some(stage))
    }

    fn from_root(root: Retained<CALayer>, stage: Option<Rc<TestBackend>>) -> Self {
        root.setMasksToBounds(true);
        let pages = Pages::new(&root);
        Self {
            root,
            stage,
            groups: Vec::new(),
            order: Vec::new(),
            colors: Colors::default(),
            pages,
            pictures: Vec::new(),
            removals: 0,
            generation: 0,
            reveal: false,
        }
    }

    /// Has the tree be as large as what it is in.
    pub(crate) fn resize(&self, bounds: CGRect) {
        match &self.stage {
            Some(stage) => stage.resize(bounds.size),
            None => self.root.setBounds(bounds),
        }
    }

    /// Where the app's views go.
    pub(crate) fn stage(&self) -> Option<&Rc<TestBackend>> {
        self.stage.as_ref()
    }

    /// Shows the tree again in the same transaction as the next sync.
    pub(crate) fn reveal_on_sync(&mut self) {
        self.reveal = true;
    }

    /// The layer that contains the scene. Its host guarantees the origin at the top-left corner.
    pub fn root(&self) -> &CALayer {
        &self.root
    }

    pub fn set_background(&mut self, color: Rgba) {
        self.root.setBackgroundColor(Some(self.colors.get(color)));
    }

    /// Takes to the nodes what changed in the scene and leaves it clean; `scale` is pixels a point.
    pub fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        let mut stats = SyncStats::default();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        if std::mem::take(&mut self.reveal) {
            self.root.setHidden(false);
        }

        scene.atlas.take_dirty();
        self.pages.begin();
        if scene.atlas.generation() != self.generation {
            self.generation = scene.atlas.generation();
            self.pages.forget_letters();
        }

        scene.take_reorder();
        let order = scene.order().iter().map(|id| id.index());
        let restack = !order.clone().eq(self.order.iter().copied());
        if restack {
            self.order.clear();
            self.order.extend(order);
        }

        let (layers, atlas, images) = scene.split_mut();
        let removed = images.removals() != self.removals;
        if removed {
            self.removals = images.removals();
            for group in &self.groups {
                let pictures = &group.pictures;
                for (node, shown) in pictures.nodes.iter().zip(&pictures.shown) {
                    if let Some(style) = &shown.1 {
                        show_picture(node, *shown, style, images, &mut self.pictures);
                    }
                }
            }
        }
        let mut ahead = 0;
        for (index, layer) in layers.iter_mut().enumerate() {
            if index == self.groups.len() {
                let container = node(&self.root);
                self.groups.push(Group {
                    quads: Nodes::by_slot(&container),
                    pictures: Nodes::by_slot(&container),
                    runs: Runs::new(&container),
                    container,
                    clipper: None,
                    clip: Rect::default(),
                    opacity: 1.0,
                    stretch: [0.0, 0.0],
                    stretching: false,
                    placed: Placed::ORIGIN,
                    stale: false,
                    follows: false,
                });
                layer.invalidate();
            }
            let group = &mut self.groups[index];
            layer.take_guest_change();
            let moved = layer.take_offset_change();
            let clipped = layer.take_clip_change();
            let mut risen = 0.0;
            if clipped && (layer.clip().is_some() || group.clipper.is_some()) {
                let clipper = group
                    .clipper
                    .get_or_insert_with(|| enclose(&self.root, &group.container));
                clipper.setMasksToBounds(layer.clip().is_some());
                let clip = layer.clip().unwrap_or_default();
                place(clipper, clip);
                let before = std::mem::replace(&mut group.clip, clip);
                slide::moved(clipper, before, clip);
                risen = slide::risen(before, clip);
                let cut = |clip: Rect| clip.w <= 0.0 || clip.h <= 0.0;
                clipper.setHidden(layer.track().is_none() && layer.clip().is_some_and(cut));
            }
            if moved && group.opacity != layer.opacity() {
                group.opacity = layer.opacity();
                group.top().setOpacity(group.opacity);
            }
            let stretch = layer.stretch();
            let resized = std::mem::replace(&mut group.stretch, stretch) != stretch;
            let Group {
                container,
                quads,
                pictures,
                runs,
                stretching,
                placed,
                stale,
                follows,
                ..
            } = group;
            let bare =
                layer.quads.is_empty() && layer.pictures.is_empty() && layer.glyphs.is_empty();
            let was_stale = std::mem::take(stale);
            let placing = moved || clipped || was_stale;
            if placing && bare {
                *stale = true;
            } else if placing {
                let now = Placed::of(&layer.placement(), [0.0, 0.0]);
                if now.position != placed.position {
                    let [x, y] = now.position.map(f64::from);
                    container.setPosition(CGPoint { x, y });
                    if !was_stale {
                        slide::shifted(container, placed.position, now.position);
                    }
                }
                if now.transform != placed.transform {
                    container.setAffineTransform(turn(now.transform));
                }
                *placed = now;
            }
            if moved && !bare {
                stats.add(0);
            }
            let tracked = layer.take_track_change();
            if tracked {
                let clipper = group.clipper.as_deref();
                follow(container, clipper, layer.track(), scale, [0.0, 0.0]);
                stats.add(0);
            }
            *follows = tracked;

            for of_group in [&mut quads.risen, &mut pictures.risen, runs.risen()] {
                *of_group = risen;
            }
            quads.trim(layer.quads.slots());
            pictures.trim(layer.pictures.slots());
            quads.grow(layer.quads.slots());
            let mut place_boxes = |first: usize, rects: &[Rect]| {
                for (slot, rect) in (first..).zip(rects) {
                    quads.place_box(slot, larger(*rect, stretch), &mut stats);
                }
            };
            if resized {
                place_boxes(0, layer.quads.rects());
            }
            layer.quads.flush_rects(place_boxes);
            let colors = &mut self.colors;
            layer.quads.flush_styles(|first, styles| {
                for (slot, style) in (first..).zip(styles) {
                    if quads.shown[slot].1 != Some(*style) {
                        quads.dress(slot, *style, colors);
                        stats.add(0);
                    }
                }
            });

            pictures.grow(layer.pictures.slots());
            let mut place_pictures = |first: usize, rects: &[Rect]| {
                for (slot, rect) in (first..).zip(rects) {
                    pictures.place_picture(slot, larger(*rect, stretch), &mut stats);
                }
            };
            if resized {
                place_pictures(0, layer.pictures.rects());
            }
            layer.pictures.flush_rects(place_pictures);
            let surfaces = &mut self.pictures;
            layer.pictures.flush_styles(|first, styles| {
                for (slot, style) in (first..).zip(styles) {
                    let shown = pictures.shown[slot];
                    if shown.1 != Some(*style) {
                        pictures.shown[slot].1 = Some(*style);
                        show_picture(&pictures.nodes[slot], shown, style, images, surfaces);
                        stats.add(0);
                    }
                }
            });

            if tracked {
                let track = layer.track().filter(|track| {
                    let changes = |pair: &[Placement]| pair[0].stretch != pair[1].stretch;
                    Instant::now() < track.end() && track.places().windows(2).any(changes)
                });
                if track.is_some() || *stretching {
                    let along = track.map(|track| (track, Timing::of(track, scale)));
                    quads.stretch_along(layer.quads.rects(), along, boxes::resize_along);
                    let round = |node: &CALayer, style: &ImageStyle, sizes: &[Rect], timing| {
                        boxes::round_along(node, style.corner_radius(), sizes, timing);
                    };
                    pictures.stretch_along(layer.pictures.rects(), along, round);
                }
                *stretching = track.is_some();
            }

            ahead += runs.plan(&mut layer.glyphs, &mut self.pages, scale);
        }
        let pages = &mut self.pages;
        for (group, layer) in self.groups.iter_mut().zip(&*layers) {
            let runs = &mut group.runs;
            runs.show(&layer.glyphs, atlas, pages, scale, &mut ahead, &mut stats);
        }
        if let Some(page) = self.pages.finish() {
            for group in &mut self.groups {
                group.runs.leave_page(page, &self.pages);
            }
        }
        if restack {
            for (depth, &index) in self.order.iter().enumerate() {
                self.groups[index].top().setZPosition(depth as f64);
            }
        }
        if let Some(stage) = self.stage.as_ref().filter(|stage| !stage.is_empty()) {
            for (depth, &index) in self.order.iter().enumerate() {
                if let Some(guest) = layers[index].guest() {
                    let follows = self.groups[index].follows;
                    stage.place(&guest, &layers[index], depth, follows, scale);
                }
            }
        }

        CATransaction::commit();
        stats
    }
}

/// Presents the scene through the system compositor, drawing nothing on the GPU from this process.
pub struct LayerBackend {
    host: Retained<CALayer>,
    tree: LayerTree,
    size: (u32, u32),
    background: Option<Rgba>,
}

impl LayerBackend {
    pub fn new(window: RawWindowHandle, width: u32, height: u32) -> Result<Self, Error> {
        let host = host_layer(window)?;
        let tree = LayerTree::on(TestBackend::new(window)?);
        let mut backend = Self {
            host,
            tree,
            size: (0, 0),
            background: None,
        };
        backend.resize(width, height);
        Ok(backend)
    }

    /// Where the app's views go.
    pub fn stage(&self) -> Option<Rc<TestBackend>> {
        self.tree.stage().cloned()
    }
}

impl WindowRenderer for LayerBackend {
    fn resize(&mut self, width: u32, height: u32) {
        if width == 0 || height == 0 || (width, height) == self.size {
            return;
        }
        self.size = (width, height);
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        self.tree.resize(self.host.bounds());
        CATransaction::commit();
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn begin_frame(&mut self) -> FrameStart {
        FrameStart::Ready
    }

    fn sync(&mut self, scene: &mut Scene, scale: f32) -> SyncStats {
        self.tree.sync(scene, scale)
    }

    fn plays_tracks(&self) -> bool {
        true
    }

    fn follows_animations(&self) -> bool {
        true
    }

    fn render(&mut self, clear: Rgba) -> u32 {
        if self.background != Some(clear) {
            self.background = Some(clear);
            CATransaction::begin();
            CATransaction::setDisableActions(true);
            self.tree.set_background(clear);
            CATransaction::commit();
        }
        0
    }

    fn present(&mut self) {}
}

#[cfg(test)]
mod tests {
    use aratu_scene::{Atlas, GlyphStyle};

    use super::*;

    /// Puts `text` in a layer, a 20 by 24 box for each letter and a gap for each space.
    fn write(scene: &mut Scene, layer: aratu_scene::LayerId, text: &str, at: [f32; 2]) {
        for (index, letter) in text.char_indices() {
            if letter == ' ' {
                continue;
            }
            let code = letter as u16;
            let style = GlyphStyle::new(code * 21 % 1000, 0, 20, 24, Rgba::BLACK);
            let x = at[0] + index as f32 * 20.0;
            scene[layer]
                .glyphs
                .insert(Rect::new(x, at[1], 20.0, 24.0), style);
        }
    }

    #[test]
    fn an_empty_layer_is_moved_once_it_holds_something() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        let mut tree = LayerTree::new();
        tree.sync(&mut scene, 1.0);
        for down in 1..=3 {
            scene[layer].set_offset([0.0, 10.0 * down as f32]);
            tree.sync(&mut scene, 1.0);
            assert_eq!(
                tree.groups[0].placed.position,
                [0.0, 0.0],
                "nothing to move"
            );
        }

        let style = QuadStyle::fill(Rgba::BLACK);
        scene[layer]
            .quads
            .insert(Rect::new(0.0, 0.0, 10.0, 10.0), style);
        tree.sync(&mut scene, 1.0);
        assert_eq!(tree.groups[0].placed.position, [0.0, 30.0]);
    }

    #[test]
    fn text_takes_a_node_per_run_and_keeps_it_while_the_run_stays() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        scene.atlas = Atlas::new(1024, 256);
        scene.atlas.allocate(1000, 24);
        for (line, y) in ["the crab goes", "sideways   and back", "the crab"]
            .iter()
            .zip([0.0, 60.0, 120.0])
        {
            write(&mut scene, layer, line, [0.0, y]);
        }
        let mut tree = LayerTree::new();

        tree.sync(&mut scene, 1.0);
        assert_eq!(tree.groups[0].runs.count(), 4, "a wide gap in the second");
        let made = tree.groups[0].runs.made();

        let last = scene[layer].glyphs.len() - 1;
        let glyphs = &mut scene[layer].glyphs;
        let id = glyphs.hit_test(145.0, 125.0).expect("the last b");
        glyphs.remove(id);
        let stats = tree.sync(&mut scene, 1.0);
        assert_eq!(scene[layer].glyphs.len(), last);
        assert_eq!(tree.groups[0].runs.count(), 4);
        assert_eq!(tree.groups[0].runs.made(), made, "no node more");
        assert!(stats.writes <= 3, "one run changed: {}", stats.writes);
    }

    #[test]
    fn an_animated_text_color_keeps_the_same_few_surfaces() {
        let mut scene = Scene::new();
        let layer = scene.push_layer();
        scene.atlas = Atlas::new(1024, 256);
        let ids: Vec<_> = (0..12_u16)
            .map(|at| {
                let [x, y, w, h] = scene.atlas.allocate(20, 24).expect("room");
                scene.atlas.write([x, y, w, h], &[255; 20 * 24]);
                let rect = Rect::new(f32::from(at) * 20.0, 0.0, 20.0, 24.0);
                let style = GlyphStyle::new(x, y, w, h, Rgba::BLACK);
                scene[layer].glyphs.insert(rect, style)
            })
            .collect();
        let mut tree = LayerTree::new();
        let mut most = 0;

        for step in 0..2_000_u32 {
            let [red, green, ..] = step.to_le_bytes();
            for id in &ids {
                let style = scene[layer].glyphs.style(*id).expect("still there");
                let color = Rgba::rgb(red, green, 90);
                scene[layer]
                    .glyphs
                    .set_style(*id, GlyphStyle { color, ..style });
            }
            tree.sync(&mut scene, 1.0);
            most = most.max(tree.pages.open_texels());
        }

        assert!(most <= 1024 * 256, "{most} texels at most");
        assert!(tree.colors.len() <= 1_024);
    }
}
