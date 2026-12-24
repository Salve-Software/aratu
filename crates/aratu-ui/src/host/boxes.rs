//! The quads of an element: its box, its shadow and its edges.

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::Insets;
use rustc_hash::FxHashMap;

use super::Host;
use super::bindings::Binding;
use super::flush::snap_from;
use super::panes::Seal;
use crate::element::Element;
use crate::element::decoration::{DecorationSpec, Gradient, Shadow};
use crate::element::props::Prop;

pub(super) struct Decoration {
    pub(super) layer: LayerId,
    pub(super) shadow: Option<(QuadId, Shadow)>,
    pub(super) border: Option<(QuadId, QuadStyle)>,
    pub(super) edges: Vec<Edge>,
}

impl Decoration {
    pub(super) fn borders_mut(&mut self) -> impl Iterator<Item = &mut QuadId> {
        let border = self.border.iter_mut().map(|(quad, _)| quad);
        let edges = self.edges.iter_mut().flat_map(|edge| &mut edge.sides);
        border.chain(edges.flatten())
    }
}

pub(super) struct Edge {
    widths: Insets,
    color: Rgba,
    sides: [Option<QuadId>; 4],
}

impl Edge {
    fn boxes(&self, rect: Rect, scale: f32) -> [Rect; 4] {
        let thick = |width: f32| {
            if width > 0.0 {
                (width * scale).round().max(1.0) / scale
            } else {
                0.0
            }
        };
        let Insets {
            top,
            right,
            bottom,
            left,
        } = self.widths;
        let [top, right, bottom, left] = [top, right, bottom, left].map(thick);
        let between = (rect.h - top - bottom).max(0.0);
        [
            Rect::new(rect.x, rect.y, rect.w, top.min(rect.h)),
            Rect::new(rect.x + rect.w - right, rect.y + top, right, between),
            Rect::new(rect.x, rect.y + rect.h - bottom, rect.w, bottom),
            Rect::new(rect.x, rect.y + top, left, between),
        ]
    }
}

pub(super) fn gradient_style(gradient: Gradient) -> QuadStyle {
    QuadStyle::gradient(gradient.from, gradient.to, gradient.radians)
}

fn shadow_style(shadow: Shadow, of: &QuadStyle) -> QuadStyle {
    let radius = match of.corner_radius() {
        0.0 => 0.0,
        radius => (radius + shadow.spread).max(0.0),
    };
    let style = QuadStyle::shadow(shadow.color, shadow.blur);
    style.radius(radius).corners(of.rounded())
}

fn shadow_rect(shadow: Shadow, rect: Rect) -> Rect {
    let [x, y] = shadow.offset;
    let around = shadow.spread;
    let (across, down) = (rect.w + 2.0 * around, rect.h + 2.0 * around);
    if rect.w > 0.0 && rect.h > 0.0 && across > 0.0 && down > 0.0 {
        Rect::new(rect.x + x - around, rect.y + y - around, across, down)
    } else {
        Rect::default()
    }
}

pub(super) fn add_shadow(
    scene: &mut Scene,
    layer: LayerId,
    node: usize,
    shadow: Prop<Shadow>,
    bindings: &mut Vec<Binding>,
) -> (QuadId, Shadow) {
    let (shadow, read) = shadow.split(Shadow::default());
    bindings.extend(read.map(|read| Binding::Shadow(node, read)));
    let quads = &mut scene[layer].quads;
    (quads.insert(Rect::default(), QuadStyle::default()), shadow)
}

pub(super) struct BoxLook {
    pub(super) style: QuadStyle,
    pub(super) has_box: bool,
    pub(super) outer_border: Option<QuadStyle>,
    pub(super) decoration: Option<Box<DecorationSpec>>,
    pub(super) gradient: Option<Box<dyn Fn() -> Gradient>>,
    pub(super) fill: Option<Box<dyn Fn() -> Rgba>>,
    pub(super) border: Option<Box<dyn Fn() -> Rgba>>,
}

impl BoxLook {
    pub(super) fn take_from(element: &mut Element, is_hit: bool) -> Self {
        let mut decoration = element.decoration.take();
        let gradient = decoration.as_mut().and_then(|spec| spec.gradient.take());
        let fill = element.background.take();
        let nothing = (0.0, Prop::Fixed(Rgba::TRANSPARENT));
        let (width, border) = std::mem::replace(&mut element.border, nothing);
        let has_box = is_hit || gradient.is_some() || fill.is_some() || width > 0.0;
        let (border, borders) = border.split(Rgba::TRANSPARENT);
        let (radius, corners) = element.rounding;
        let round = |style: QuadStyle| style.radius(radius).corners(corners);
        let line = QuadStyle::fill(Rgba::TRANSPARENT).border(width, border);
        let has_line = gradient.is_some() && width > 0.0;
        let (style, gradients, fills) = if let Some(gradient) = gradient {
            let (gradient, gradients) = gradient.split(Gradient::default());
            (gradient_style(gradient), gradients, None)
        } else {
            let fill = fill.unwrap_or(Prop::Fixed(Rgba::TRANSPARENT));
            let (fill, fills) = fill.split(Rgba::TRANSPARENT);
            (QuadStyle::fill(fill).border(width, border), None, fills)
        };
        Self {
            style: round(style),
            has_box,
            outer_border: has_line.then(|| round(line)),
            decoration,
            gradient: gradients,
            fill: fills,
            border: borders,
        }
    }
}

#[derive(Default)]
pub(super) struct Boxes {
    pub(super) styles: Vec<QuadStyle>,
    pub(super) quads: Vec<Option<(LayerId, QuadId)>>,
    pub(super) by_quad: FxHashMap<(LayerId, QuadId), usize>,
    pub(super) decorations: FxHashMap<usize, Decoration>,
    pub(super) changed_styles: Vec<usize>,
    pub(super) changed_decorations: Vec<usize>,
}

impl Host {
    pub(super) fn add_box(&mut self, scene: &mut Scene, pane: usize, node: usize) {
        let layer = self.layer_for(scene, pane);
        self.add_box_in(scene, layer, node);
    }

    fn add_box_in(&mut self, scene: &mut Scene, layer: LayerId, node: usize) {
        let quad = self.insert_quad(scene, layer, node, self.boxes.styles[node]);
        self.boxes.quads[node] = Some((layer, quad));
    }

    pub(super) fn add_decorated_box(
        &mut self,
        scene: &mut Scene,
        (pane, node): (usize, usize),
        has_box: bool,
        spec: DecorationSpec,
        border: Option<QuadStyle>,
        bindings: &mut Vec<Binding>,
    ) {
        let layer = if spec.shadow.is_some() {
            self.layer_under(scene, pane, Seal::UnlessItSpreads)
        } else {
            self.layer_for(scene, pane)
        };
        let shadow = spec.shadow;
        let shadow = shadow.map(|shadow| add_shadow(scene, layer, node, shadow, bindings));
        if has_box {
            self.add_box_in(scene, layer, node);
        }
        let border = border.map(|line| (self.insert_quad(scene, layer, node, line), line));
        let edges = self.add_edges(scene, layer, node, spec.edges, bindings);
        let decoration = Decoration {
            layer,
            shadow,
            border,
            edges,
        };
        self.boxes.decorations.insert(node, decoration);
    }

    pub(super) fn remove_box(&mut self, scene: &mut Scene, node: usize) -> Option<LayerId> {
        let trim = self.boxes.decorations.get(&node).map(|trim| trim.layer);
        let Some((layer, quad)) = self.boxes.quads[node].take() else {
            return trim;
        };
        scene[layer].quads.remove(quad);
        self.boxes.by_quad.remove(&(layer, quad));
        Some(layer)
    }

    pub(super) fn move_box(
        &mut self,
        scene: &mut Scene,
        node: usize,
        layer: LayerId,
    ) -> Option<LayerId> {
        let mut take = |from: LayerId, quad: QuadId| {
            let (rect, style) = scene[from].quads.remove(quad).unwrap_or_default();
            let taken = scene[layer].quads.insert(rect, style);
            if let Some(node) = self.boxes.by_quad.remove(&(from, quad)) {
                self.boxes.by_quad.insert((layer, taken), node);
            }
            taken
        };
        let mut before = None;
        let mut trim = self.boxes.decorations.get_mut(&node);
        if let Some(trim) = trim.as_deref_mut()
            && let Some((shadow, _)) = &mut trim.shadow
        {
            *shadow = take(trim.layer, *shadow);
        }
        if let Some((from, quad)) = &mut self.boxes.quads[node] {
            before = Some(*from);
            (*from, *quad) = (layer, take(*from, *quad));
        }
        if let Some(trim) = trim {
            let from = std::mem::replace(&mut trim.layer, layer);
            before = Some(from);
            for quad in trim.borders_mut() {
                *quad = take(from, *quad);
            }
        }
        before
    }

    pub(super) fn insert_quad(
        &mut self,
        scene: &mut Scene,
        layer: LayerId,
        node: usize,
        style: QuadStyle,
    ) -> QuadId {
        let quad = scene[layer].quads.insert(Rect::default(), style);
        self.boxes.by_quad.insert((layer, quad), node);
        quad
    }

    pub(super) fn add_edges(
        &mut self,
        scene: &mut Scene,
        layer: LayerId,
        node: usize,
        edges: Vec<(Insets, Prop<Rgba>)>,
        bindings: &mut Vec<Binding>,
    ) -> Vec<Edge> {
        let edges = edges.into_iter().enumerate().map(|(at, (widths, color))| {
            let (color, read) = color.split(Rgba::TRANSPARENT);
            bindings.extend(read.map(|read| Binding::Edge(node, at, read)));
            let style = QuadStyle::fill(color);
            let sides = [widths.top, widths.right, widths.bottom, widths.left];
            let sides = sides.map(|width| {
                if width > 0.0 {
                    Some(self.insert_quad(scene, layer, node, style))
                } else {
                    None
                }
            });
            Edge {
                widths,
                color,
                sides,
            }
        });
        edges.collect()
    }

    pub(super) fn place_decoration(&self, scene: &mut Scene, node: usize, scale: f32) {
        let Some(trim) = self.boxes.decorations.get(&node) else {
            return;
        };
        let corner = self.panes.corner_of(trim.layer);
        let rect = snap_from(corner, self.nodes.frames[node], scale);
        let quads = &mut scene[trim.layer].quads;
        if let Some((quad, shadow)) = trim.shadow {
            quads.set_rect(quad, shadow_rect(shadow, rect));
            quads.set_style(quad, shadow_style(shadow, &self.boxes.styles[node]));
        }
        if let Some((quad, style)) = trim.border {
            quads.set_rect(quad, rect);
            quads.set_style(quad, style);
        }
        for edge in &trim.edges {
            for (side, rect) in edge.sides.iter().zip(edge.boxes(rect, scale)) {
                if let Some(quad) = *side {
                    quads.set_rect(quad, rect);
                    quads.set_style(quad, QuadStyle::fill(edge.color));
                }
            }
        }
    }

    pub(super) fn remove_decoration(&mut self, scene: &mut Scene, node: usize) {
        let Some(trim) = self.boxes.decorations.remove(&node) else {
            return;
        };
        let shadow = trim.shadow.map(|(quad, _)| quad);
        let border = trim.border.map(|(quad, _)| quad);
        let edges = trim.edges.iter().flat_map(|edge| edge.sides).flatten();
        for quad in shadow.into_iter().chain(border).chain(edges) {
            scene[trim.layer].quads.remove(quad);
            self.boxes.by_quad.remove(&(trim.layer, quad));
        }
    }

    pub(super) fn color_behind(&self, node: Option<usize>) -> Rgba {
        let mut seen = Rgba::TRANSPARENT;
        for node in self.ancestors(node) {
            seen = seen.over(self.boxes.styles[node].fill);
            if seen.0[3] == u8::MAX {
                break;
            }
        }
        seen
    }

    pub(super) fn set_gradient(&mut self, node: usize, gradient: Gradient) {
        let style = &mut self.boxes.styles[node];
        let next = gradient_style(gradient);
        let next = next.radius(style.corner_radius()).corners(style.rounded());
        if *style != next {
            *style = next;
            self.boxes.changed_styles.push(node);
        }
    }

    pub(super) fn set_shadow(&mut self, node: usize, shadow: Shadow) {
        let trim = self.boxes.decorations.get_mut(&node);
        if let Some((_, shown)) = trim.and_then(|trim| trim.shadow.as_mut())
            && *shown != shadow
        {
            *shown = shadow;
            self.boxes.changed_decorations.push(node);
        }
    }

    pub(super) fn set_edge(&mut self, node: usize, at: usize, color: Rgba) {
        let trim = self.boxes.decorations.get_mut(&node);
        if let Some(edge) = trim.and_then(|trim| trim.edges.get_mut(at))
            && edge.color != color
        {
            edge.color = color;
            self.boxes.changed_decorations.push(node);
        }
    }

    pub(super) fn set_outer_border(&mut self, node: usize, color: Rgba) -> bool {
        let trim = self.boxes.decorations.get_mut(&node);
        let Some((_, style)) = trim.and_then(|trim| trim.border.as_mut()) else {
            return false;
        };
        if style.border_color != color {
            style.border_color = color;
            self.boxes.changed_decorations.push(node);
        }
        true
    }

    pub(super) fn set_fill(&mut self, node: usize, color: Rgba) {
        if self.boxes.styles[node].fill != color {
            self.boxes.styles[node].fill = color;
            self.boxes.changed_styles.push(node);
        }
    }

    pub(super) fn set_border(&mut self, node: usize, color: Rgba) {
        if !self.set_outer_border(node, color) && self.boxes.styles[node].border_color != color {
            self.boxes.styles[node].border_color = color;
            self.boxes.changed_styles.push(node);
        }
    }
}
