use std::cell::RefCell;
use std::collections::HashMap;

use aratu_reactive::{Signal, effect, signal, unowned, untrack};
use aratu_scene::{Atlas, GlyphId, GlyphStyle, LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::Insets;
use aratu_text::{Paragraph, TextStyle, TextSystem};
use taffy::prelude::{AvailableSpace, Size, Style, TaffyTree};

use crate::element::{Element, Prop, Restyle};

const ATLAS_SIZE: u32 = 1024;

type Tap = Box<dyn FnMut()>;

enum Binding {
    Layout(usize, Restyle),
    Fill(usize, Box<dyn Fn() -> Rgba>),
    Ink(usize, Box<dyn Fn() -> Rgba>),
    Text(usize, Box<dyn Fn() -> String>),
}

/// A block of text: the content, and the glyphs it put in the scene, relative to its corner.
struct Label {
    content: String,
    paragraph: Paragraph,
    glyphs: Vec<(GlyphId, Rect)>,
    shaped_for: Option<(f32, f32)>,
    origin: [f32; 2],
    stale: bool,
}

/// The mounted screen: one column per property, indexed by node, in paint order.
struct Host {
    tree: TaffyTree<usize>,
    layout_nodes: Vec<taffy::NodeId>,
    parents: Vec<Option<usize>>,
    /// Where each node's subtree ends; in pre-order it is one contiguous range.
    subtree_ends: Vec<usize>,
    /// Each node's box on the screen, before rounding to the pixel.
    frames: Vec<Rect>,
    /// Nodes with layout to redo, in themselves or in some descendant.
    touched: Vec<bool>,
    resized: Vec<bool>,
    styles: Vec<QuadStyle>,
    quads: Vec<Option<QuadId>>,
    label_of: Vec<Option<usize>>,
    labels: Vec<Label>,
    emitted: Vec<(Rect, GlyphStyle)>,
    taps: HashMap<usize, Tap>,
    by_quad: HashMap<QuadId, usize>,
    text: Option<TextSystem>,
    layer: Option<LayerId>,
    view: (f32, f32, f32),
    layout_dirty: bool,
    restyled: Vec<usize>,
    recolored: Vec<usize>,
}

impl Default for Host {
    fn default() -> Self {
        let mut tree = TaffyTree::new();
        tree.disable_rounding();
        Self {
            tree,
            layout_nodes: Vec::new(),
            parents: Vec::new(),
            subtree_ends: Vec::new(),
            frames: Vec::new(),
            touched: Vec::new(),
            resized: Vec::new(),
            styles: Vec::new(),
            quads: Vec::new(),
            label_of: Vec::new(),
            labels: Vec::new(),
            emitted: Vec::new(),
            taps: HashMap::new(),
            by_quad: HashMap::new(),
            text: None,
            layer: None,
            view: (0.0, 0.0, 0.0),
            layout_dirty: false,
            restyled: Vec::new(),
            recolored: Vec::new(),
        }
    }
}

thread_local! {
    static SAFE_AREA: Signal<Insets> = unowned(|| signal(Insets::default()));
    static HOST: RefCell<Host> = RefCell::new(Host::default());
}

fn with<R>(f: impl FnOnce(&mut Host) -> R) -> R {
    HOST.with_borrow_mut(f)
}

impl Host {
    fn add(
        &mut self,
        scene: &mut Scene,
        layer: LayerId,
        element: Element,
        parent: Option<usize>,
        bindings: &mut Vec<Binding>,
    ) -> taffy::NodeId {
        let node = self.layout_nodes.len();
        let fill = match &element.background {
            Some(Prop::Fixed(color)) => Some(*color),
            Some(Prop::Reactive(_)) => Some(Rgba::TRANSPARENT),
            None => None,
        };
        let style = QuadStyle::fill(fill.unwrap_or(Rgba::TRANSPARENT))
            .radius(element.radius)
            .border(element.border.0, element.border.1);
        let quad = fill.map(|_| scene[layer].quads.insert(Rect::default(), style));

        self.layout_nodes.push(taffy::NodeId::new(0));
        self.parents.push(parent);
        self.subtree_ends.push(node + 1);
        self.frames.push(Rect::default());
        self.touched.push(false);
        self.resized.push(false);
        self.styles.push(style);
        self.quads.push(quad);
        self.label_of.push(None);
        if let Some(quad) = quad {
            self.by_quad.insert(quad, node);
        }
        if let Some(tap) = element.on_tap {
            self.taps.insert(node, tap);
        }
        if let Some(Prop::Reactive(color)) = element.background {
            bindings.push(Binding::Fill(node, color));
        }
        for restyle in element.restyles {
            bindings.push(Binding::Layout(node, restyle));
        }

        let layout_node = match element.text {
            Some(spec) => {
                let content = match spec.content {
                    Prop::Fixed(content) => content,
                    Prop::Reactive(content) => {
                        bindings.push(Binding::Text(node, content));
                        String::new()
                    }
                };
                let color = match spec.color {
                    Prop::Fixed(color) => color,
                    Prop::Reactive(color) => {
                        bindings.push(Binding::Ink(node, color));
                        Rgba::TRANSPARENT
                    }
                };
                let style = TextStyle::new(spec.size, color);
                let paragraph = self
                    .text
                    .get_or_insert_with(TextSystem::new)
                    .paragraph(&content, style);
                self.label_of[node] = Some(self.labels.len());
                self.labels.push(Label {
                    content,
                    paragraph,
                    glyphs: Vec::new(),
                    shaped_for: None,
                    origin: [0.0, 0.0],
                    stale: true,
                });
                if scene.atlas.is_empty() {
                    scene.atlas = Atlas::new(ATLAS_SIZE, ATLAS_SIZE);
                }
                self.tree.new_leaf_with_context(element.layout, node)
            }
            None => {
                let children: Vec<_> = element
                    .children
                    .into_iter()
                    .map(|child| self.add(scene, layer, child, Some(node), bindings))
                    .collect();
                self.tree.new_with_children(element.layout, &children)
            }
        }
        .expect("taffy accepts any style and its own node ids");
        self.layout_nodes[node] = layout_node;
        self.subtree_ends[node] = self.layout_nodes.len();
        layout_node
    }

    fn touch(&mut self, mut node: usize) {
        while !self.touched[node] {
            self.touched[node] = true;
            match self.parents[node] {
                Some(parent) => node = parent,
                None => break,
            }
        }
    }

    fn layout_style(&self, node: usize) -> Style {
        self.tree
            .style(self.layout_nodes[node])
            .expect("every node was created in this tree")
            .clone()
    }

    fn set_layout_style(&mut self, node: usize, style: Style) {
        if self.layout_style(node) != style {
            self.tree
                .set_style(self.layout_nodes[node], style)
                .expect("every node was created in this tree");
            self.layout_dirty = true;
            self.touch(node);
        }
    }

    fn set_ink(&mut self, node: usize, color: Rgba) {
        let Some(label) = self.label_of[node] else {
            return;
        };
        let paragraph = &mut self.labels[label].paragraph;
        if paragraph.color() != color {
            paragraph.set_color(color);
            self.recolored.push(label);
        }
    }

    fn set_fill(&mut self, node: usize, color: Rgba) {
        if self.styles[node].fill != color {
            self.styles[node].fill = color;
            self.restyled.push(node);
        }
    }

    fn set_text(&mut self, node: usize, content: String) {
        let Some(label) = self.label_of[node] else {
            return;
        };
        let label = &mut self.labels[label];
        if label.content != content {
            if let Some(text) = self.text.as_mut() {
                text.set_text(&mut label.paragraph, &content);
            }
            label.content = content;
            label.stale = true;
            self.layout_dirty = true;
            self.tree
                .mark_dirty(self.layout_nodes[node])
                .expect("every node was created in this tree");
            self.touch(node);
        }
    }

    fn flush(&mut self, scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
        let Some(layer) = self.layer else {
            return 0;
        };
        let mut placed = 0;
        if self.layout_dirty || self.view != (width, height, scale) {
            let rescaled = self.view.2 != scale;
            self.view = (width, height, scale);
            self.layout_dirty = false;
            self.lay_out(width, height);
            placed = self.place(scene, layer, scale, rescaled);
        }
        for label in self.recolored.drain(..) {
            let label = &self.labels[label];
            let glyphs = &mut scene[layer].glyphs;
            for (glyph, _) in &label.glyphs {
                if let Some(mut style) = glyphs.style(*glyph) {
                    style.color = label.paragraph.color();
                    glyphs.set_style(*glyph, style);
                }
            }
        }
        for node in self.restyled.drain(..) {
            if let Some(quad) = self.quads[node] {
                scene[layer].quads.set_style(quad, self.styles[node]);
            }
        }
        placed
    }

    fn lay_out(&mut self, width: f32, height: f32) {
        let Host {
            tree,
            label_of,
            labels,
            text,
            ..
        } = self;
        let space = Size {
            width: AvailableSpace::Definite(width),
            height: AvailableSpace::Definite(height),
        };
        tree.compute_layout_with_measure(self.layout_nodes[0], space, |input, _, node, style| {
            taffy::compute_leaf_layout(
                input,
                style,
                |_, _| 0.0,
                |known, available| {
                    let (Some(node), Some(text)) = (node, text.as_mut()) else {
                        return Size::ZERO;
                    };
                    let Some(label) = label_of[*node] else {
                        return Size::ZERO;
                    };
                    let label = &mut labels[label];
                    let limit = known.width.or(match available.width {
                        AvailableSpace::Definite(limit) => Some(limit),
                        _ => None,
                    });
                    text.set_width(&mut label.paragraph, limit);
                    let (width, height) = label.paragraph.extent();
                    Size {
                        width: width.ceil(),
                        height,
                    }
                },
            )
        })
        .expect("the root is a node of this tree");
    }

    fn place(&mut self, scene: &mut Scene, layer: LayerId, scale: f32, everything: bool) -> usize {
        let mut placed = 0;
        let mut next = 0;
        while next < self.frames.len() {
            let node = next;
            let layout = self.tree.unrounded_layout(self.layout_nodes[node]);
            let parent = self.parents[node];
            let origin = parent.map_or(Rect::default(), |parent| self.frames[parent]);
            let frame = Rect::new(
                origin.x + layout.location.x,
                origin.y + layout.location.y,
                layout.size.width,
                layout.size.height,
            );
            let before = self.frames[node];
            let inherited = parent.is_some_and(|parent| self.resized[parent]);
            if !(everything || inherited || self.touched[node] || frame != before) {
                next = self.subtree_ends[node];
                continue;
            }
            next = node + 1;
            placed += 1;
            self.frames[node] = frame;
            self.touched[node] = false;
            self.resized[node] = frame.w != before.w || frame.h != before.h;

            let rect = snap(frame, scale);
            if let Some(quad) = self.quads[node] {
                scene[layer].quads.set_rect(quad, rect);
            }
            if let Some(label) = self.label_of[node] {
                self.place_label(scene, layer, label, frame, [rect.x, rect.y], scale);
            }
        }
        placed
    }

    fn place_label(
        &mut self,
        scene: &mut Scene,
        layer: LayerId,
        label: usize,
        frame: Rect,
        at: [f32; 2],
        scale: f32,
    ) {
        let Some(text) = self.text.as_mut() else {
            return;
        };
        let label = &mut self.labels[label];
        let ([x, y], width) = (at, frame.w);
        if frame.w <= 0.0 || frame.h <= 0.0 {
            let glyphs = &mut scene[layer].glyphs;
            for (glyph, _) in label.glyphs.drain(..) {
                glyphs.remove(glyph);
            }
            label.shaped_for = None;
        } else if label.stale || label.shaped_for != Some((width, scale)) {
            let emitted = &mut self.emitted;
            text.set_width(&mut label.paragraph, Some(width));
            text.emit(&label.paragraph, scale, &mut scene.atlas, |glyph, style| {
                emitted.push((glyph, style))
            });
            let glyphs = &mut scene[layer].glyphs;
            let count = emitted.len();
            for (index, (relative, style)) in emitted.drain(..).enumerate() {
                let rect = relative.at(x + relative.x, y + relative.y);
                match label.glyphs.get_mut(index) {
                    Some((glyph, kept)) => {
                        glyphs.set_rect(*glyph, rect);
                        glyphs.set_style(*glyph, style);
                        *kept = relative;
                    }
                    None => label.glyphs.push((glyphs.insert(rect, style), relative)),
                }
            }
            for (glyph, _) in label.glyphs.drain(count..) {
                glyphs.remove(glyph);
            }
            label.stale = false;
            label.shaped_for = Some((width, scale));
        } else if label.origin != at {
            let glyphs = &mut scene[layer].glyphs;
            for (glyph, relative) in &label.glyphs {
                glyphs.set_position(*glyph, x + relative.x, y + relative.y);
            }
        }
        label.origin = at;
    }

    fn tappable(&self, mut node: usize) -> Option<usize> {
        loop {
            if self.taps.contains_key(&node) {
                return Some(node);
            }
            node = self.parents[node]?;
        }
    }
}

/// Rounds the edges of the box to the nearest physical pixel.
fn snap(frame: Rect, scale: f32) -> Rect {
    let edge = |value: f32| (value * scale).round() / scale;
    let (x, y) = (edge(frame.x), edge(frame.y));
    Rect::new(
        x,
        y,
        edge(frame.x + frame.w) - x,
        edge(frame.y + frame.h) - y,
    )
}

pub(crate) fn mount(scene: &mut Scene, root: Element) {
    let layer = scene.push_layer();
    let bindings = with(|host| {
        let mut bindings = Vec::new();
        *host = Host::default();
        host.layer = Some(layer);
        host.layout_dirty = true;
        host.add(scene, layer, root, None, &mut bindings);
        bindings
    });
    for binding in bindings {
        match binding {
            Binding::Layout(node, restyle) => effect(move || {
                let mut style = with(|host| host.layout_style(node));
                restyle(&mut style);
                with(|host| host.set_layout_style(node, style));
            }),
            Binding::Fill(node, color) => effect(move || {
                let color = color();
                with(|host| host.set_fill(node, color));
            }),
            Binding::Ink(node, color) => effect(move || {
                let color = color();
                with(|host| host.set_ink(node, color));
            }),
            Binding::Text(node, content) => effect(move || {
                let content = content();
                with(|host| host.set_text(node, content));
            }),
        };
    }
}

/// What system UI covers at each edge of the view; a reactive property that reads it
/// follows the view.
pub fn safe_area() -> Insets {
    SAFE_AREA.with(|area| area.get())
}

pub(crate) fn set_safe_area(insets: Insets) {
    SAFE_AREA.with(|area| {
        if untrack(|| area.get()) != insets {
            area.set(insets);
        }
    });
}

/// Applies what changed to the scene and returns how many nodes had to be placed again.
pub(crate) fn flush(scene: &mut Scene, width: f32, height: f32, scale: f32) -> usize {
    with(|host| host.flush(scene, width, height, scale))
}

/// The element with `on_tap` nearest to the point, going up through the parents.
pub(crate) fn tappable_at(scene: &Scene, x: f32, y: f32) -> Option<usize> {
    let hit = scene.hit_test(x, y)?;
    with(|host| {
        let node = *host.by_quad.get(&hit.quad)?;
        host.tappable(node)
    })
}

pub(crate) fn tap(node: usize) {
    let Some(mut handler) = with(|host| host.taps.remove(&node)) else {
        return;
    };
    handler();
    with(|host| host.taps.insert(node, handler));
}
