use std::collections::HashMap;
use std::ptr::NonNull;

use aratu_render::{FrameStart, SyncStats, WindowRenderer};
use aratu_scene::{Atlas, AtlasRegion, GlyphStyle, QuadStyle, Rect, Rgba, Scene};
use objc2::msg_send;
use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2_core_foundation::{CFRetained, CFType, CGPoint, CGRect, CGSize};
use objc2_core_graphics::CGColor;
use objc2_io_surface::{IOSurfaceLockOptions, IOSurfaceRef};
use objc2_quartz_core::{CALayer, CATransaction};
use raw_window_handle::RawWindowHandle;

use crate::gpu::Error;
use crate::surface::bgra_surface;

const ORIGIN: CGPoint = CGPoint { x: 0.0, y: 0.0 };
const GROUP: usize = 16;

fn node(parent: &CALayer) -> Retained<CALayer> {
    let node = CALayer::new();
    node.setAnchorPoint(ORIGIN);
    parent.addSublayer(&node);
    node
}

fn place(node: &CALayer, rect: Rect) {
    node.setHidden(rect.w <= 0.0 || rect.h <= 0.0);
    node.setPosition(CGPoint {
        x: f64::from(rect.x),
        y: f64::from(rect.y),
    });
    node.setBounds(CGRect {
        origin: ORIGIN,
        size: CGSize {
            width: f64::from(rect.w),
            height: f64::from(rect.h),
        },
    });
}

/// Os nós de um `Store`: uma `CALayer` por slot, e o que cada uma mostra agora.
///
/// Ficam em grupos do tamanho de uma página suja: o compositor refaz a lista de irmãos de
/// quem mudou, e assim ela tem 64 nós, não a camada inteira.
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
    container: Retained<CALayer>,
    quads: Nodes<QuadStyle>,
    glyphs: Nodes<GlyphStyle>,
}

/// O atlas de glifos já multiplicado por uma cor, pronto para ser o `contents` de um nó.
struct Tint {
    surface: CFRetained<IOSurfaceRef>,
    color: Rgba,
}

impl Tint {
    fn new(atlas: &Atlas, color: Rgba) -> Option<Self> {
        let (width, height) = atlas.size();
        let tint = Self {
            surface: bgra_surface(width, height)?,
            color,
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
}

/// A cena como uma árvore de `CALayer`: um nó por quad e por glifo, desenhados pelo
/// compositor do sistema. Mudar uma cor ou uma posição é mudar uma propriedade de um nó.
pub struct LayerTree {
    root: Retained<CALayer>,
    groups: Vec<Group>,
    colors: HashMap<Rgba, CFRetained<CGColor>>,
    tints: HashMap<Rgba, Tint>,
    atlas_size: (u32, u32),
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
            colors: HashMap::new(),
            tints: HashMap::new(),
            atlas_size: (0, 0),
        }
    }

    /// A camada que contém a cena. Quem a hospeda garante a origem no canto de cima à esquerda.
    pub fn root(&self) -> &CALayer {
        &self.root
    }

    pub fn set_background(&mut self, color: Rgba) {
        let color = cached(&mut self.colors, color);
        self.root.setBackgroundColor(Some(color));
    }

    /// Leva aos nós o que mudou na cena desde a última vez e deixa a cena limpa.
    pub fn sync(&mut self, scene: &mut Scene) -> SyncStats {
        let mut stats = SyncStats::default();
        CATransaction::begin();
        CATransaction::setDisableActions(true);

        if !scene.atlas.is_empty() && scene.atlas.size() != self.atlas_size {
            self.atlas_size = scene.atlas.size();
            self.tints.clear();
            for layer in scene.layers_mut() {
                layer.glyphs.invalidate();
            }
        }
        if let Some(region) = scene.atlas.take_dirty() {
            for tint in self.tints.values() {
                stats.add(tint.write(&scene.atlas, region));
            }
        }

        let (atlas_width, atlas_height) = self.atlas_size;
        let (layers, atlas) = scene.split();
        for (index, layer) in layers.iter_mut().enumerate() {
            if index == self.groups.len() {
                let container = node(&self.root);
                self.groups.push(Group {
                    quads: Nodes::new(&container),
                    glyphs: Nodes::new(&container),
                    container,
                });
                layer.invalidate();
            }
            let Group {
                container,
                quads,
                glyphs,
            } = &mut self.groups[index];
            if layer.take_offset_change() {
                let [x, y] = layer.offset();
                container.setPosition(CGPoint {
                    x: f64::from(x),
                    y: f64::from(y),
                });
                stats.add(0);
            }

            quads.grow(layer.quads.slots());
            layer.quads.flush_rects(|first, rects| {
                for (slot, rect) in (first..).zip(rects) {
                    if quads.shown[slot].0 != *rect {
                        quads.shown[slot].0 = *rect;
                        place(&quads.nodes[slot], *rect);
                        stats.add(0);
                    }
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

            glyphs.grow(layer.glyphs.slots());
            layer.glyphs.flush_rects(|first, rects| {
                for (slot, rect) in (first..).zip(rects) {
                    if glyphs.shown[slot].0 != *rect {
                        glyphs.shown[slot].0 = *rect;
                        place(&glyphs.nodes[slot], *rect);
                        stats.add(0);
                    }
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
                    let node = &glyphs.nodes[slot];
                    if recolored {
                        // SAFETY: an `IOSurface` is one of the object types a layer accepts
                        // as its contents.
                        unsafe { node.setContents(Some(tint.as_contents())) };
                    }
                    let [x, y, width, height] = style.atlas.map(f64::from);
                    node.setContentsRect(CGRect {
                        origin: CGPoint {
                            x: x / f64::from(atlas_width),
                            y: y / f64::from(atlas_height),
                        },
                        size: CGSize {
                            width: width / f64::from(atlas_width),
                            height: height / f64::from(atlas_height),
                        },
                    });
                    stats.add(0);
                }
            });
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

/// Apresenta a cena pelo compositor do sistema, sem desenhar nada na GPU do processo.
pub struct LayerBackend {
    host: Retained<CALayer>,
    tree: LayerTree,
    size: (u32, u32),
    background: Option<Rgba>,
}

impl LayerBackend {
    pub fn new(window: RawWindowHandle, width: u32, height: u32) -> Result<Self, Error> {
        let host: Option<Retained<CALayer>> = match window {
            RawWindowHandle::AppKit(handle) => {
                // SAFETY: the handle names the window's `NSView`, which winit keeps alive for
                // as long as the window exists.
                let view: &AnyObject = unsafe { handle.ns_view.cast().as_ref() };
                // SAFETY: `NSView` has both methods; `layer` returns a `CALayer` or nil.
                unsafe {
                    let _: () = msg_send![view, setWantsLayer: true];
                    msg_send![view, layer]
                }
            }
            RawWindowHandle::UiKit(handle) => {
                // SAFETY: as above, for the `UIView`, whose `layer` is never nil.
                let view: &AnyObject = unsafe { handle.ui_view.cast().as_ref() };
                // SAFETY: `UIView` has `layer`, which returns a `CALayer`.
                unsafe { msg_send![view, layer] }
            }
            _ => return Err(Error::UnsupportedWindow),
        };
        let host = host.ok_or(Error::UnsupportedWindow)?;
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
