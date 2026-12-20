use std::collections::HashMap;
use std::ptr::NonNull;

use aratu_render::{FrameStart, SyncStats, WindowRenderer};
use aratu_scene::{
    Atlas, AtlasRegion, GlyphStyle, Image, ImageStyle, Images, Layer, QuadStyle, Rect, Rgba, Scene,
    Transform,
};
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType, CGAffineTransform, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::{CALayer, CATransaction};
use raw_window_handle::RawWindowHandle;

use crate::gpu::Error;
use crate::host::host_layer;
use crate::surface::bgra_surface;

const ORIGIN: CGPoint = CGPoint { x: 0.0, y: 0.0 };
const GROUP: usize = 16;
const TINT_ROWS: u32 = 64;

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

fn place(node: &CALayer, rect: Rect) {
    node.setHidden(rect.w <= 0.0 || rect.h <= 0.0);
    position(node, rect);
    node.setBounds(CGRect {
        origin: ORIGIN,
        size: CGSize {
            width: f64::from(rect.w),
            height: f64::from(rect.h),
        },
    });
}

/// The nodes of a `Store`: one `CALayer` per slot, and what each one shows now.
///
/// They sit in groups of `GROUP`: the compositor rebuilds the sibling list of whatever
/// changed, and this way that list is short instead of the whole layer.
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

struct Group {
    /// Cuts `container` to the scene layer's clip; made when the layer first has one, so a
    /// layer that never clips is one node shallower for the compositor.
    clipper: Option<Retained<CALayer>>,
    container: Retained<CALayer>,
    quads: Nodes<QuadStyle>,
    pictures: Nodes<ImageStyle>,
    glyphs: Nodes<GlyphStyle>,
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

/// Where a group's container sits in its clipper: a layer that is not turned moves by its
/// position alone, so scrolling sets one property; a turned one keeps its position at the
/// origin and moves by the translation of its transform, which also sets one.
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

    fn of(layer: &Layer) -> Self {
        let clip = layer.clip().unwrap_or_default();
        let transform = layer.transform();
        let [x, y] = transform.apply(layer.offset());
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

    /// Shows `style.source` of the image. An edge of the source inside the image is moved in by
    /// half a texel, so the compositor's filtering does not take in the texels beyond it.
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

/// What a picture node shows: its image's surface, made on first use, or nothing once the
/// image left the scene.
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

/// The glyph atlas already multiplied by a color, ready to be the `contents` of a node.
struct Tint {
    surface: CFRetained<IOSurfaceRef>,
    color: Rgba,
    height: u32,
}

impl Tint {
    /// As tall as the rows the atlas has in use, not as the atlas: the surface is all resident.
    fn new(atlas: &Atlas, color: Rgba) -> Option<Self> {
        let (width, full) = atlas.size();
        let height = atlas
            .used_height()
            .max(TINT_ROWS)
            .next_power_of_two()
            .min(full);
        let tint = Self {
            surface: bgra_surface(width, height)?,
            color,
            height,
        };
        let used = AtlasRegion {
            x: 0,
            y: 0,
            width,
            height: atlas.used_height(),
        };
        tint.write(atlas, used);
        Some(tint)
    }

    fn write(&self, atlas: &Atlas, region: AtlasRegion) -> u64 {
        if region.width == 0 || region.height == 0 {
            return 0;
        }
        let options = IOSurfaceLockOptions::empty();
        // SAFETY: a null seed is allowed.
        if unsafe { self.surface.lock(options, std::ptr::null_mut()) } != 0 {
            return 0;
        }
        let stride = self.surface.bytes_per_row();
        let base: NonNull<u8> = self.surface.base_address().cast();
        let (atlas_width, _) = atlas.size();
        let Rgba([red, green, blue, alpha]) = self.color;
        let tinted = |channel: u8, coverage: u8| -> u8 {
            let value = u32::from(channel) * u32::from(alpha) * u32::from(coverage);
            ((value + 32_512) / 65_025) as u8
        };
        for row in region.y..region.y + region.height {
            let from = (row * atlas_width + region.x) as usize;
            let coverage = &atlas.pixels()[from..from + region.width as usize];
            let offset = row as usize * stride + region.x as usize * 4;
            // SAFETY: while locked, the surface maps one `stride`-byte row per atlas row at
            // `base`, and the region lies inside the atlas, whose size the surface has.
            let line = unsafe {
                std::slice::from_raw_parts_mut(base.as_ptr().add(offset), coverage.len() * 4)
            };
            for (texel, &coverage) in line.chunks_exact_mut(4).zip(coverage) {
                texel.copy_from_slice(&[
                    tinted(blue, coverage),
                    tinted(green, coverage),
                    tinted(red, coverage),
                    tinted(255, coverage),
                ]);
            }
        }
        // SAFETY: the surface was locked above with these same options.
        unsafe { self.surface.unlock(options, std::ptr::null_mut()) };
        u64::from(region.width * region.height) * 4
    }

    fn as_contents(&self) -> &AnyObject {
        let object: &CFType = &self.surface;
        object.as_ref()
    }

    fn holds(&self, atlas: &Atlas) -> bool {
        atlas.used_height() <= self.height
    }

    fn show(&self, node: &CALayer, style: &GlyphStyle, atlas_width: u32, replace: bool) {
        if replace {
            // SAFETY: an `IOSurface` is one of the object types a layer accepts as its contents.
            unsafe { node.setContents(Some(self.as_contents())) };
        }
        let [x, y, width, height] = style.atlas.map(f64::from);
        let (across, down) = (f64::from(atlas_width), f64::from(self.height));
        node.setContentsRect(CGRect {
            origin: CGPoint {
                x: x / across,
                y: y / down,
            },
            size: CGSize {
                width: width / across,
                height: height / down,
            },
        });
    }
}

/// The scene as a `CALayer` tree: one node per quad and per glyph, drawn by the system
/// compositor. Changing a color or a position is changing one property of one node.
pub struct LayerTree {
    root: Retained<CALayer>,
    groups: Vec<Group>,
    /// The scene layers back to front, as the groups are stacked now.
    order: Vec<usize>,
    colors: HashMap<Rgba, CFRetained<CGColor>>,
    tints: HashMap<Rgba, Tint>,
    pictures: Vec<Option<Picture>>,
    removals: u64,
    atlas_size: (u32, u32),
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
            tints: HashMap::new(),
            pictures: Vec::new(),
            removals: 0,
            atlas_size: (0, 0),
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

        if !scene.atlas.is_empty() && scene.atlas.size() != self.atlas_size {
            self.atlas_size = scene.atlas.size();
            self.tints.clear();
            for layer in scene.layers_mut() {
                layer.glyphs.invalidate();
            }
        }
        let (atlas_width, _) = self.atlas_size;
        let outgrown: Vec<Rgba> = self
            .tints
            .values()
            .filter(|tint| !tint.holds(&scene.atlas))
            .map(|tint| tint.color)
            .collect();
        for color in &outgrown {
            if let Some(tint) = Tint::new(&scene.atlas, *color) {
                self.tints.insert(*color, tint);
            }
        }
        if let Some(region) = scene.atlas.take_dirty() {
            for tint in self.tints.values() {
                if !outgrown.contains(&tint.color) {
                    stats.add(tint.write(&scene.atlas, region));
                }
            }
        }
        for group in &self.groups {
            let glyphs = &group.glyphs;
            for (node, shown) in glyphs.nodes.iter().zip(&glyphs.shown) {
                if let Some(style) = &shown.1
                    && outgrown.contains(&style.color)
                    && let Some(tint) = self.tints.get(&style.color)
                {
                    tint.show(node, style, atlas_width, true);
                }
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
                clipper.setHidden(
                    layer
                        .clip()
                        .is_some_and(|clip| clip.w <= 0.0 || clip.h <= 0.0),
                );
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
                let now = Placed::of(layer);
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
            layer.glyphs.flush_rects(|first, rects| {
                for (slot, rect) in (first..).zip(rects) {
                    glyphs.place(slot, *rect, &mut stats);
                }
            });
            let tints = &mut self.tints;
            layer.glyphs.flush_styles(|first, styles| {
                for (slot, style) in (first..).zip(styles) {
                    if glyphs.shown[slot].1 == Some(*style) {
                        continue;
                    }
                    let tint = match tints.get(&style.color) {
                        Some(tint) => tint,
                        None => {
                            let Some(tint) = Tint::new(atlas, style.color) else {
                                continue;
                            };
                            tints.entry(style.color).or_insert(tint)
                        }
                    };
                    let recolored = glyphs.shown[slot]
                        .1
                        .is_none_or(|shown| shown.color != style.color);
                    glyphs.shown[slot].1 = Some(*style);
                    tint.show(&glyphs.nodes[slot], style, atlas_width, recolored);
                    stats.add(0);
                }
            });
        }
        if restack {
            for (depth, &index) in self.order.iter().enumerate() {
                self.groups[index].top().setZPosition(depth as f64);
            }
        }

        CATransaction::commit();
        stats
    }
}

fn cached(colors: &mut HashMap<Rgba, CFRetained<CGColor>>, color: Rgba) -> &CGColor {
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
