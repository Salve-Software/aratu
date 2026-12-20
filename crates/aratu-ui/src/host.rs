use std::cell::RefCell;
use std::collections::HashMap;

use aratu_reactive::effect;
use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use taffy::prelude::{AvailableSpace, Size, TaffyTree};

use crate::element::{Element, Prop};

type Tap = Box<dyn FnMut()>;
type Binding = (usize, Box<dyn Fn() -> Rgba>);

/// A tela montada: uma coluna por propriedade, indexada pelo nó, em ordem de pintura.
#[derive(Default)]
struct Host {
    tree: TaffyTree<()>,
    layout_nodes: Vec<taffy::NodeId>,
    parents: Vec<Option<usize>>,
    origins: Vec<[f32; 2]>,
    styles: Vec<QuadStyle>,
    quads: Vec<Option<QuadId>>,
    taps: HashMap<usize, Tap>,
    by_quad: HashMap<QuadId, usize>,
    layer: Option<LayerId>,
    size: (f32, f32),
    layout_dirty: bool,
    restyled: Vec<usize>,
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
            bindings.push((node, color));
        }

        let children: Vec<_> = element
            .children
            .into_iter()
            .map(|child| self.add(scene, layer, child, Some(node), bindings))
            .collect();
        let layout_node = self
            .tree
            .new_with_children(element.layout, &children)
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

    fn flush(&mut self, scene: &mut Scene, width: f32, height: f32) {
        let Some(layer) = self.layer else {
            return;
        };
        if self.layout_dirty || self.size != (width, height) {
            self.size = (width, height);
            self.layout_dirty = false;
            let space = Size {
                width: AvailableSpace::Definite(width),
                height: AvailableSpace::Definite(height),
            };
            self.tree
                .compute_layout(self.layout_nodes[0], space)
                .expect("the root is a node of this tree");
            for node in 0..self.layout_nodes.len() {
                let layout = self
                    .tree
                    .layout(self.layout_nodes[node])
                    .expect("every node was created in this tree");
                let [x, y] = match self.parents[node] {
                    Some(parent) => self.origins[parent],
                    None => [0.0, 0.0],
                };
                let origin = [x + layout.location.x, y + layout.location.y];
                self.origins[node] = origin;
                if let Some(quad) = self.quads[node] {
                    let rect =
                        Rect::new(origin[0], origin[1], layout.size.width, layout.size.height);
                    scene[layer].quads.set_rect(quad, rect);
                }
            }
        }
        for node in self.restyled.drain(..) {
            if let Some(quad) = self.quads[node] {
                scene[layer].quads.set_style(quad, self.styles[node]);
            }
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
    for (node, color) in bindings {
        effect(move || {
            let color = color();
            with(|host| host.set_fill(node, color));
        });
    }
}

pub(crate) fn flush(scene: &mut Scene, width: f32, height: f32) {
    with(|host| host.flush(scene, width, height));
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
