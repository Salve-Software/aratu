use std::cell::RefCell;
use std::collections::HashMap;

use aratu_reactive::effect;
use aratu_scene::{Atlas, GlyphId, LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_text::{Paragraph, TextStyle, TextSystem};
use taffy::prelude::{AvailableSpace, Size, TaffyTree};

use crate::element::{Element, Prop};

const ATLAS_SIZE: u32 = 1024;

type Tap = Box<dyn FnMut()>;

enum Binding {
    Fill(usize, Box<dyn Fn() -> Rgba>),
    Text(usize, Box<dyn Fn() -> String>),
}

/// Um bloco de texto: o conteúdo, e os glifos que ele pôs na cena, relativos ao seu canto.
struct Label {
    content: String,
    paragraph: Paragraph,
    glyphs: Vec<(GlyphId, Rect)>,
    placed_at: Option<(Rect, f32)>,
    stale: bool,
}

/// A tela montada: uma coluna por propriedade, indexada pelo nó, em ordem de pintura.
struct Host {
    tree: TaffyTree<usize>,
    layout_nodes: Vec<taffy::NodeId>,
    parents: Vec<Option<usize>>,
    origins: Vec<[f32; 2]>,
    styles: Vec<QuadStyle>,
    quads: Vec<Option<QuadId>>,
    taps: HashMap<usize, Tap>,
    by_quad: HashMap<QuadId, usize>,
    labels: HashMap<usize, Label>,
    text: Option<TextSystem>,
    layer: Option<LayerId>,
    view: (f32, f32, f32),
    layout_dirty: bool,
    restyled: Vec<usize>,
}

impl Default for Host {
    fn default() -> Self {
        Self {
            tree: TaffyTree::new(),
            layout_nodes: Vec::new(),
            parents: Vec::new(),
            origins: Vec::new(),
            styles: Vec::new(),
            quads: Vec::new(),
            taps: HashMap::new(),
            by_quad: HashMap::new(),
            labels: HashMap::new(),
            text: None,
            layer: None,
            view: (0.0, 0.0, 0.0),
            layout_dirty: false,
            restyled: Vec::new(),
        }
    }
}

thread_local! {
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
        self.origins.push([0.0, 0.0]);
        self.styles.push(style);
        self.quads.push(quad);
        if let Some(quad) = quad {
            self.by_quad.insert(quad, node);
        }
        if let Some(tap) = element.on_tap {
            self.taps.insert(node, tap);
        }
        if let Some(Prop::Reactive(color)) = element.background {
            bindings.push(Binding::Fill(node, color));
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
                let style = TextStyle::new(spec.size, spec.color);
                let paragraph = self
                    .text
                    .get_or_insert_with(TextSystem::new)
                    .paragraph(&content, style);
                self.labels.insert(
                    node,
                    Label {
                        content,
                        paragraph,
                        glyphs: Vec::new(),
                        placed_at: None,
                        stale: true,
                    },
                );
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
        layout_node
    }

    fn set_fill(&mut self, node: usize, color: Rgba) {
        if self.styles[node].fill != color {
            self.styles[node].fill = color;
            self.restyled.push(node);
        }
    }

    fn set_text(&mut self, node: usize, content: String) {
        let Some(label) = self.labels.get_mut(&node) else {
            return;
        };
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
        }
    }

    fn flush(&mut self, scene: &mut Scene, width: f32, height: f32, scale: f32) {
        let Some(layer) = self.layer else {
            return;
        };
        if self.layout_dirty || self.view != (width, height, scale) {
            self.view = (width, height, scale);
            self.layout_dirty = false;
            self.lay_out(width, height);
            self.place(scene, layer, scale);
        }
        for node in self.restyled.drain(..) {
            if let Some(quad) = self.quads[node] {
                scene[layer].quads.set_style(quad, self.styles[node]);
            }
        }
    }

    fn lay_out(&mut self, width: f32, height: f32) {
        let Host {
            tree, labels, text, ..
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
                    let Some(label) = labels.get_mut(node) else {
                        return Size::ZERO;
                    };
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

    fn place(&mut self, scene: &mut Scene, layer: LayerId, scale: f32) {
        for node in 0..self.layout_nodes.len() {
            let layout = self
                .tree
                .layout(self.layout_nodes[node])
                .expect("every node was created in this tree");
            let [x, y] = match self.parents[node] {
                Some(parent) => self.origins[parent],
                None => [0.0, 0.0],
            };
            let rect = Rect::new(
                x + layout.location.x,
                y + layout.location.y,
                layout.size.width,
                layout.size.height,
            );
            self.origins[node] = [rect.x, rect.y];
            if let Some(quad) = self.quads[node] {
                scene[layer].quads.set_rect(quad, rect);
            }
            let (Some(label), Some(text)) = (self.labels.get_mut(&node), self.text.as_mut()) else {
                continue;
            };
            let reshape = label.stale
                || label
                    .placed_at
                    .is_none_or(|(at, at_scale)| at.w != rect.w || at_scale != scale);
            if reshape {
                for (glyph, _) in label.glyphs.drain(..) {
                    scene[layer].glyphs.remove(glyph);
                }
                let mut placed = Vec::new();
                text.set_width(&mut label.paragraph, Some(rect.w));
                text.emit(&label.paragraph, scale, &mut scene.atlas, |glyph, style| {
                    placed.push((glyph, style))
                });
                let glyphs = &mut scene[layer].glyphs;
                label.glyphs = placed
                    .into_iter()
                    .map(|(glyph, style)| {
                        let at = glyph.at(rect.x + glyph.x, rect.y + glyph.y);
                        (glyphs.insert(at, style), glyph)
                    })
                    .collect();
                label.stale = false;
            } else if label.placed_at.is_none_or(|(at, _)| at != rect) {
                for (glyph, relative) in &label.glyphs {
                    scene[layer].glyphs.set_position(
                        *glyph,
                        rect.x + relative.x,
                        rect.y + relative.y,
                    );
                }
            }
            label.placed_at = Some((rect, scale));
        }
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
            Binding::Fill(node, color) => effect(move || {
                let color = color();
                with(|host| host.set_fill(node, color));
            }),
            Binding::Text(node, content) => effect(move || {
                let content = content();
                with(|host| host.set_text(node, content));
            }),
        };
    }
}

pub(crate) fn flush(scene: &mut Scene, width: f32, height: f32, scale: f32) {
    with(|host| host.flush(scene, width, height, scale));
}

/// O elemento com `on_tap` mais próximo do ponto, subindo pelos pais.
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
