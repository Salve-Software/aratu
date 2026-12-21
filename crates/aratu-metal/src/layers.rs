use std::collections::HashMap;
use std::ptr::NonNull;
use std::time::Instant;

use aratu_render::{FrameStart, SyncStats, WindowRenderer};
use aratu_scene::{
    Atlas, GlyphStyle, Image, ImageStyle, Images, Placement, QuadStyle, Rect, Rgba, Scene, Track,
    Transform,
};
use objc2::rc::Retained;
use objc2_core_foundation::{CFRetained, CFType, CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::{CALayer, CATransaction, CATransform3D};
use raw_window_handle::RawWindowHandle;

use crate::gpu::Error;
use crate::host::host_layer;
use crate::surface::bgra_surface;
use crate::tints::Tints;
use crate::tracks::{self, Timing};

const ORIGIN: CGPoint = CGPoint { x: 0.0, y: 0.0 };
const GROUP: usize = 16;
/// Sheets tried in one sync, each twice as large, until the glyphs shown fit.
const MOST_SHEETS: usize = 4;
/// Colors kept made; past it they start over, as an animated color goes through any number.
const MOST_COLORS: usize = 1024;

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

/// A `CALayer` per slot of a `Store`, in groups, so that a change rebuilds a short sibling list.
struct Nodes<S> {
    parent: Retained<CALayer>,
    pages: Vec<Retained<CALayer>>,
    nodes: Vec<Retained<CALayer>>,
    shown: Vec<(Rect, Option<S>)>,
}

impl<S: Copy + PartialEq> Nodes<S> {
    fn new(container: &CALayer) -> Self {
        Self {
            parent: node(container),
            pages: Vec::new(),
            nodes: Vec::new(),
            shown: Vec::new(),
        }
    }

    /// Hides the nodes past `slots`: a store that was emptied no longer has them.
    fn trim(&mut self, slots: usize) {
        for slot in slots..self.nodes.len() {
            if self.shown[slot] != (Rect::default(), None) {
                self.nodes[slot].setHidden(true);
                self.shown[slot] = (Rect::default(), None);
            }
        }
    }

    fn place(&mut self, slot: usize, rect: Rect, stats: &mut SyncStats) {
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
        self.shown[slot].0 = rect;
        stats.add(0);
    }

    fn grow(&mut self, slots: usize) {
        while self.nodes.len() < slots {
            if self.nodes.len() == self.pages.len() * GROUP {
                self.pages.push(node(&self.parent));
            }
            let node = node(&self.pages[self.nodes.len() / GROUP]);
            node.setHidden(true);
            self.nodes.push(node);
            self.shown.push((Rect::default(), None));
        }
    }
}

impl Nodes<Tinted> {
    /// Shows a glyph on a node that does not show it yet, once the sheet has room for it.
    fn tint(
        &mut self,
        slot: usize,
        atlas: &Atlas,
        style: &GlyphStyle,
        tints: &mut Tints,
        stats: &mut SyncStats,
    ) {
        let (rect, before) = self.shown[slot];
        if rect.w <= 0.0 || before.is_some_and(|before| before.style == *style) {
            return;
        }
        let mut sheet = before.map_or(0, |before| before.sheet);
        if let Some(region) = tints.find(atlas, style) {
            tints.show(&self.nodes[slot], region, sheet != tints.generation());
            sheet = tints.generation();
        }
        self.shown[slot].1 = Some(Tinted {
            style: *style,
            sheet,
        });
        stats.add(0);
    }

    /// The glyphs on the nodes in sight.
    fn styles(&self) -> impl Iterator<Item = GlyphStyle> {
        let seen = self.shown.iter().filter(|(rect, _)| rect.w > 0.0);
        seen.filter_map(|(_, tinted)| Some(tinted.as_ref()?.style))
    }

    /// Shows every glyph again from a new sheet, and lets go of the old one on hidden nodes.
    fn tint_again(&mut self, atlas: &Atlas, tints: &mut Tints) {
        for (node, (rect, shown)) in self.nodes.iter().zip(&mut self.shown) {
            let Some(tinted) = shown else { continue };
            if rect.w <= 0.0 {
                // SAFETY: clearing the contents is always allowed.
                unsafe { node.setContents(None) };
                *shown = None;
            } else if let Some(region) = tints.find(atlas, &tinted.style) {
                tints.show(node, region, tinted.sheet != tints.generation());
                tinted.sheet = tints.generation();
            }
        }
    }

    /// Forgets what the nodes show, so that they show it again.
    fn forget(&mut self) {
        for (_, shown) in &mut self.shown {
            *shown = None;
        }
    }
}

struct Group {
    clipper: Option<Retained<CALayer>>,
    container: Retained<CALayer>,
    quads: Nodes<QuadStyle>,
    pictures: Nodes<ImageStyle>,
    glyphs: Nodes<Tinted>,
    opacity: f32,
    placed: Placed,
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
struct Placed {
    position: [f32; 2],
    transform: Transform,
}

impl Placed {
    const ORIGIN: Self = Self {
        position: [0.0, 0.0],
        transform: Transform::IDENTITY,
    };

    fn of(place: &Placement) -> Self {
        let clip = place.clip.unwrap_or_default();
        let transform = place.transform;
        let [x, y] = transform.apply(place.offset);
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

/// Has the compositor take a group along a track by itself, or leaves it where it is.
fn follow(container: &CALayer, clipper: Option<&CALayer>, track: Option<&Track>) {
    let track = track.filter(|track| Instant::now() < track.end());
    let Some(track) = track else {
        tracks::stop(container);
        if let Some(clipper) = clipper {
            tracks::stop(clipper);
        }
        return;
    };
    let timing = Timing::of(track);
    let places = track.places();
    let placed: Vec<Placed> = places.iter().map(Placed::of).collect();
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
fn turn(transform: Transform) -> CGAffineTransform {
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
    node.setCornerRadius(f64::from(style.radius));
    node.setMasksToBounds(style.radius > 0.0);
}

/// What a glyph node shows, and the generation of the sheet it shows it from.
#[derive(Clone, Copy, PartialEq)]
struct Tinted {
    style: GlyphStyle,
    sheet: u32,
}

/// The scene as `CALayer`s, a node per quad and glyph, drawn by the system compositor.
pub struct LayerTree {
    root: Retained<CALayer>,
    groups: Vec<Group>,
    order: Vec<usize>,
    colors: HashMap<Rgba, CFRetained<CGColor>>,
    tints: Tints,
    returned: Vec<usize>,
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
    pub fn new() -> Self {
        let root = CALayer::new();
        root.setAnchorPoint(ORIGIN);
        root.setMasksToBounds(true);
        Self {
            root,
            groups: Vec::new(),
            order: Vec::new(),
            colors: HashMap::new(),
            tints: Tints::default(),
            returned: Vec::new(),
            pictures: Vec::new(),
            removals: 0,
            generation: 0,
            reveal: false,
        }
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
        let color = cached(&mut self.colors, color);
        self.root.setBackgroundColor(Some(color));
    }

    /// Takes to the nodes what changed in the scene since last time and leaves the scene clean.
    pub fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        let mut stats = SyncStats::default();
        CATransaction::begin();
        CATransaction::setDisableActions(true);
        if std::mem::take(&mut self.reveal) {
            self.root.setHidden(false);
        }

        scene.atlas.take_dirty();
        if scene.atlas.generation() != self.generation {
            self.generation = scene.atlas.generation();
            self.tints = Tints::default();
            for group in &mut self.groups {
                group.glyphs.forget();
            }
            for layer in scene.layers_mut() {
                layer.glyphs.invalidate();
            }
        }

        scene.take_reorder();
        let order = scene.order().iter().map(|id| id.index());
        let restack = !order.clone().eq(self.order.iter().copied());
        if restack {
            self.order.clear();
            self.order.extend(order);
        }

        let (layers, atlas, images) = scene.split();
        let removed = images.removals() != self.removals;
        if removed {
            self.removals = images.removals();
            for group in &self.groups {
                let pictures = &group.pictures;
                for (node, shown) in pictures.nodes.iter().zip(&pictures.shown) {
                    if let Some(style) = &shown.1 {
                        show_picture(node, style, images, &mut self.pictures);
                    }
                }
            }
        }
        for (index, layer) in layers.iter_mut().enumerate() {
            if index == self.groups.len() {
                let container = node(&self.root);
                self.groups.push(Group {
                    quads: Nodes::new(&container),
                    pictures: Nodes::new(&container),
                    glyphs: Nodes::new(&container),
                    container,
                    clipper: None,
                    opacity: 1.0,
                    placed: Placed::ORIGIN,
                });
                layer.invalidate();
            }
            let group = &mut self.groups[index];
            let moved = layer.take_offset_change();
            let clipped = layer.take_clip_change();
            if clipped && (layer.clip().is_some() || group.clipper.is_some()) {
                let clipper = group
                    .clipper
                    .get_or_insert_with(|| enclose(&self.root, &group.container));
                clipper.setMasksToBounds(layer.clip().is_some());
                place(clipper, layer.clip().unwrap_or_default());
                let cut = |clip: Rect| clip.w <= 0.0 || clip.h <= 0.0;
                clipper.setHidden(layer.track().is_none() && layer.clip().is_some_and(cut));
            }
            if moved && group.opacity != layer.opacity() {
                group.opacity = layer.opacity();
                group.top().setOpacity(group.opacity);
            }
            let Group {
                container,
                quads,
                pictures,
                glyphs,
                placed,
                ..
            } = group;
            if moved || clipped {
                let now = Placed::of(&layer.placement());
                if now.position != placed.position {
                    let [x, y] = now.position.map(f64::from);
                    container.setPosition(CGPoint { x, y });
                }
                if now.transform != placed.transform {
                    container.setAffineTransform(turn(now.transform));
                }
                *placed = now;
            }
            if moved {
                stats.add(0);
            }
            if layer.take_track_change() {
                follow(container, group.clipper.as_deref(), layer.track());
                stats.add(0);
            }

            quads.trim(layer.quads.slots());
            pictures.trim(layer.pictures.slots());
            glyphs.trim(layer.glyphs.slots());
            quads.grow(layer.quads.slots());
            layer.quads.flush_rects(|first, rects| {
                for (slot, rect) in (first..).zip(rects) {
                    quads.place(slot, *rect, &mut stats);
                }
            });
            let colors = &mut self.colors;
            layer.quads.flush_styles(|first, styles| {
                for (slot, style) in (first..).zip(styles) {
                    if quads.shown[slot].1 != Some(*style) {
                        quads.shown[slot].1 = Some(*style);
                        let node = &quads.nodes[slot];
                        node.setBackgroundColor(Some(cached(colors, style.fill)));
                        node.setCornerRadius(f64::from(style.radius));
                        node.setBorderWidth(f64::from(style.border_width));
                        node.setBorderColor(Some(cached(colors, style.border_color)));
                        stats.add(0);
                    }
                }
            });

            pictures.grow(layer.pictures.slots());
            layer.pictures.flush_rects(|first, rects| {
                for (slot, rect) in (first..).zip(rects) {
                    pictures.place(slot, *rect, &mut stats);
                }
            });
            let surfaces = &mut self.pictures;
            layer.pictures.flush_styles(|first, styles| {
                for (slot, style) in (first..).zip(styles) {
                    if pictures.shown[slot].1 != Some(*style) {
                        pictures.shown[slot].1 = Some(*style);
                        show_picture(&pictures.nodes[slot], style, images, surfaces);
                        stats.add(0);
                    }
                }
            });

            glyphs.grow(layer.glyphs.slots());
            let mut returned = std::mem::take(&mut self.returned);
            layer.glyphs.flush_rects(|first, rects| {
                for (slot, rect) in (first..).zip(rects) {
                    glyphs.place(slot, *rect, &mut stats);
                    if rect.w > 0.0 && glyphs.shown[slot].1.is_none() {
                        returned.push(slot);
                    }
                }
            });
            let tints = &mut self.tints;
            layer.glyphs.flush_styles(|first, styles| {
                for (slot, style) in (first..).zip(styles) {
                    glyphs.tint(slot, atlas, style, tints, &mut stats);
                }
            });
            for slot in returned.drain(..) {
                let style = &layer.glyphs.styles()[slot];
                glyphs.tint(slot, atlas, style, tints, &mut stats);
            }
            self.returned = returned;
        }
        for _ in 0..MOST_SHEETS {
            if !self.tints.is_full() {
                break;
            }
            let shown = self.groups.iter().flat_map(|group| group.glyphs.styles());
            self.tints = self.tints.successor(shown);
            for group in &mut self.groups {
                group.glyphs.tint_again(atlas, &mut self.tints);
            }
        }
        if restack {
            for (depth, &index) in self.order.iter().enumerate() {
                self.groups[index].top().setZPosition(depth as f64);
            }
        }

        self.tints.unlock();
        CATransaction::commit();
        stats
    }
}

fn cached(colors: &mut HashMap<Rgba, CFRetained<CGColor>>, color: Rgba) -> &CGColor {
    if colors.len() >= MOST_COLORS && !colors.contains_key(&color) {
        colors.clear();
    }
    colors.entry(color).or_insert_with(|| {
        let [red, green, blue, alpha] = color.0.map(|channel| f64::from(channel) / 255.0);
        CGColor::new_srgb(red, green, blue, alpha)
    })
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
        let tree = LayerTree::new();
        tree.root()
            .setGeometryFlipped(cfg!(target_os = "macos") && !host.contentsAreFlipped());
        host.addSublayer(tree.root());
        let mut backend = Self {
            host,
            tree,
            size: (0, 0),
            background: None,
        };
        backend.resize(width, height);
        Ok(backend)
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
        self.tree.root().setPosition(ORIGIN);
        self.tree.root().setBounds(self.host.bounds());
        CATransaction::commit();
    }

    fn size(&self) -> (u32, u32) {
        self.size
    }

    fn begin(&mut self) -> FrameStart {
        FrameStart::Ready
    }

    fn sync(&mut self, scene: &mut Scene, _scale: f32) -> SyncStats {
        self.tree.sync(scene)
    }

    fn plays_tracks(&self) -> bool {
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
    use super::*;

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
            tree.sync(&mut scene);
            most = most.max(tree.tints.texels());
        }

        assert!(most <= 8 * 2 * 12 * 21 * 25, "{most} texels at most");
        assert!(tree.colors.len() <= MOST_COLORS);
    }
}
