//! What an element paints besides its own quad: a shadow under it, and lines inside its edges.

use aratu_scene::{LayerId, QuadId, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::Insets;
use rustc_hash::FxHashMap;

use super::Host;
use super::bindings::Binding;
use crate::element::Element;
use crate::element::looks::{Gradient, Shadow, TrimSpec};
use crate::element::props::Prop;

/// The quads an element has besides its own, all of them in its layer.
pub(super) struct Trim {
    pub(super) layer: LayerId,
    pub(super) shadow: Option<(QuadId, Shadow)>,
    pub(super) border: Option<(QuadId, QuadStyle)>,
    pub(super) edges: Vec<Edge>,
}

impl Trim {
    /// The quads over the element's own.
    pub(super) fn lines_mut(&mut self) -> impl Iterator<Item = &mut QuadId> {
        let border = self.border.iter_mut().map(|(quad, _)| quad);
        let edges = self.edges.iter_mut().flat_map(|edge| &mut edge.sides);
        border.chain(edges.flatten())
    }
}

/// A line inside each side of an element that has a width there.
pub(super) struct Edge {
    widths: Insets,
    color: Rgba,
    sides: [Option<QuadId>; 4],
}

impl Edge {
    /// The boxes of the lines at the top, right, bottom and left, that meet and do not overlap, each
    /// whole pixels thick.
    fn boxes(&self, rect: Rect, scale: f32) -> [Rect; 4] {
        let thick = |width: f32| match width > 0.0 {
            true => (width * scale).round().max(1.0) / scale,
            false => 0.0,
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

/// The style of the shadow of a box, as much rounder than it as the shadow spreads past it.
fn shadow_style(shadow: Shadow, of: &QuadStyle) -> QuadStyle {
    let radius = match of.corner_radius() {
        0.0 => 0.0,
        radius => (radius + shadow.spread).max(0.0),
    };
    let style = QuadStyle::shadow(shadow.color, shadow.blur);
    style.radius(radius).corners(of.rounded())
}

/// Where the shadow of a box is, which an empty one has none of.
fn shadow_rect(shadow: Shadow, rect: Rect) -> Rect {
    let [x, y] = shadow.offset;
    let around = shadow.spread;
    let (across, down) = (rect.w + 2.0 * around, rect.h + 2.0 * around);
    match rect.w > 0.0 && rect.h > 0.0 && across > 0.0 && down > 0.0 {
        true => Rect::new(rect.x + x - around, rect.y + y - around, across, down),
        false => Rect::default(),
    }
}

/// Puts an element's shadow in the scene, which comes before the quads it goes under.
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

/// How the box of an element looks as it is mounted, and what tells how it does from then on.
pub(super) struct Look {
    pub(super) style: QuadStyle,
    has_box: bool,
    line: Option<QuadStyle>,
    trim: Option<Box<TrimSpec>>,
    gradients: Option<Box<dyn Fn() -> Gradient>>,
    fills: Option<Box<dyn Fn() -> Rgba>>,
    borders: Option<Box<dyn Fn() -> Rgba>>,
}

impl Look {
    /// Takes how an element looks out of it; one that `is_hit` has a box with nothing to show too.
    pub(super) fn take(element: &mut Element, is_hit: bool) -> Self {
        let mut trim = element.trim.take();
        let gradient = trim.as_mut().and_then(|trim| trim.gradient.take());
        let fill = element.background.take();
        let has_box = is_hit || gradient.is_some() || fill.is_some();
        let nothing = (0.0, Prop::Fixed(Rgba::TRANSPARENT));
        let (width, border) = std::mem::replace(&mut element.border, nothing);
        let (border, borders) = border.split(Rgba::TRANSPARENT);
        let (radius, corners) = element.round;
        let round = |style: QuadStyle| style.radius(radius).corners(corners);
        let line = QuadStyle::fill(Rgba::TRANSPARENT).border(width, border);
        let has_line = gradient.is_some() && width > 0.0;
        let (style, gradients, fills) = match gradient {
            Some(gradient) => {
                let (gradient, gradients) = gradient.split(Gradient::default());
                (gradient_style(gradient), gradients, None)
            }
            None => {
                let fill = fill.unwrap_or(Prop::Fixed(Rgba::TRANSPARENT));
                let (fill, fills) = fill.split(Rgba::TRANSPARENT);
                (QuadStyle::fill(fill).border(width, border), None, fills)
            }
        };
        Self {
            style: round(style),
            has_box,
            line: has_line.then(|| round(line)),
            trim,
            gradients,
            fills,
            borders,
        }
    }

    pub(super) fn has_trim(&self) -> bool {
        self.trim.is_some()
    }
}

/// The box of each node, and which of them the scene has to be told of again.
#[derive(Default)]
pub(super) struct Boxes {
    pub(super) styles: Vec<QuadStyle>,
    pub(super) quads: Vec<Option<(LayerId, QuadId)>>,
    pub(super) by_quad: FxHashMap<(LayerId, QuadId), usize>,
    pub(super) trims: FxHashMap<usize, Trim>,
    pub(super) restyled: Vec<usize>,
    pub(super) retrimmed: Vec<usize>,
}

impl Host {
    /// Puts what an element looks like in the scene, and has it follow what tells of that.
    pub(super) fn add_look(
        &mut self,
        scene: &mut Scene,
        pane: usize,
        node: usize,
        look: Look,
        bindings: &mut Vec<Binding>,
    ) {
        if look.has_box || look.trim.is_some() {
            let layer = self.layer_in(scene, pane);
            let (shadow, edges) = look
                .trim
                .map_or((None, None), |trim| (trim.shadow, Some(trim.edges)));
            let shadow = shadow.map(|shadow| add_shadow(scene, layer, node, shadow, bindings));
            if look.has_box {
                let quad = self.insert_quad(scene, layer, node, look.style);
                self.boxes.quads[node] = Some((layer, quad));
            }
            if let Some(edges) = edges {
                let border = look.line;
                let border = border.map(|line| (self.insert_quad(scene, layer, node, line), line));
                let edges = self.add_edges(scene, layer, node, edges, bindings);
                let trim = Trim {
                    layer,
                    shadow,
                    border,
                    edges,
                };
                self.boxes.trims.insert(node, trim);
            }
        }
        bindings.extend(look.gradients.map(|read| Binding::Gradient(node, read)));
        bindings.extend(look.fills.map(|read| Binding::Fill(node, read)));
        bindings.extend(look.borders.map(|read| Binding::Border(node, read)));
    }

    /// Takes the box of a node out of the scene; gives the layer that it and its trim were in.
    pub(super) fn remove_box(&mut self, scene: &mut Scene, node: usize) -> Option<LayerId> {
        let trim = self.boxes.trims.get(&node).map(|trim| trim.layer);
        let Some((layer, quad)) = self.boxes.quads[node].take() else {
            return trim;
        };
        scene[layer].quads.remove(quad);
        self.boxes.by_quad.remove(&(layer, quad));
        Some(layer)
    }

    /// A quad that is `node`'s for whoever hits it.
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

    /// Puts lines inside the sides of an element in the scene, over its own quad.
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
            let sides = sides.map(|width| match width > 0.0 {
                true => Some(self.insert_quad(scene, layer, node, style)),
                false => None,
            });
            Edge {
                widths,
                color,
                sides,
            }
        });
        edges.collect()
    }

    /// Puts the quads around an element's own where its box is, in the colors they have now.
    pub(super) fn place_trim(&self, scene: &mut Scene, node: usize, rect: Rect, scale: f32) {
        let Some(trim) = self.boxes.trims.get(&node) else {
            return;
        };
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

    pub(super) fn remove_trim(&mut self, scene: &mut Scene, node: usize) {
        let Some(trim) = self.boxes.trims.remove(&node) else {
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

    pub(super) fn set_gradient(&mut self, node: usize, gradient: Gradient) {
        let style = &mut self.boxes.styles[node];
        let next = gradient_style(gradient);
        let next = next.radius(style.corner_radius()).corners(style.rounded());
        if *style != next {
            *style = next;
            self.boxes.restyled.push(node);
        }
    }

    pub(super) fn set_shadow(&mut self, node: usize, shadow: Shadow) {
        let trim = self.boxes.trims.get_mut(&node);
        if let Some((_, shown)) = trim.and_then(|trim| trim.shadow.as_mut())
            && *shown != shadow
        {
            *shown = shadow;
            self.boxes.retrimmed.push(node);
        }
    }

    pub(super) fn set_edge(&mut self, node: usize, at: usize, color: Rgba) {
        let trim = self.boxes.trims.get_mut(&node);
        if let Some(edge) = trim.and_then(|trim| trim.edges.get_mut(at))
            && edge.color != color
        {
            edge.color = color;
            self.boxes.retrimmed.push(node);
        }
    }

    /// Colors a border that is a quad apart from the element's own, if it has one.
    pub(super) fn set_outer_border(&mut self, node: usize, color: Rgba) -> bool {
        let trim = self.boxes.trims.get_mut(&node);
        let Some((_, style)) = trim.and_then(|trim| trim.border.as_mut()) else {
            return false;
        };
        if style.border_color != color {
            style.border_color = color;
            self.boxes.retrimmed.push(node);
        }
        true
    }

    pub(super) fn set_fill(&mut self, node: usize, color: Rgba) {
        if self.boxes.styles[node].fill != color {
            self.boxes.styles[node].fill = color;
            self.boxes.restyled.push(node);
        }
    }

    pub(super) fn set_border(&mut self, node: usize, color: Rgba) {
        if !self.set_outer_border(node, color) && self.boxes.styles[node].border_color != color {
            self.boxes.styles[node].border_color = color;
            self.boxes.restyled.push(node);
        }
    }
}
