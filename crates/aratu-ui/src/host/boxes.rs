//! The quads of an element: its box, its shadow and its edges.

use aratu_scene::{Gradient, LayerId, LazyStore, QuadId, QuadKind, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::Insets;
use rustc_hash::FxHashMap;

use super::Host;
use super::bindings::{Binding, ColorOf};
use super::flush::snap_from;
use super::panes::Seal;
use crate::element::Element;
use crate::element::decoration::{DecorationSpec, Shadow};
use crate::element::media::Media;
use crate::element::props::Prop;

pub(super) struct Decoration {
    pub(super) layer: LayerId,
    ramp: Option<Gradient>,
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

    pub(super) fn border_widths(&self) -> impl Iterator<Item = Insets> + '_ {
        let border = self.border.iter();
        let border = border.map(|(_, style)| Insets::all(style.border_width()));
        border.chain(self.edges.iter().map(|edge| edge.widths))
    }

    fn last_border(&self) -> Option<QuadId> {
        let edges = self.edges.iter().flat_map(|edge| edge.sides);
        let edge = edges.flatten().last();
        edge.or(self.border.map(|(quad, _)| quad))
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

fn shadow_style(shadow: Shadow, of: &QuadStyle) -> QuadStyle {
    let wider = |radius: f32| {
        if radius > 0.0 {
            (radius + shadow.spread).max(0.0)
        } else {
            0.0
        }
    };
    QuadStyle::shadow(shadow.color, shadow.blur).with_radii(of.radii().map(wider))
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

pub(super) fn paint_over(
    quads: &mut LazyStore<QuadStyle>,
    under: Option<QuadId>,
    (rect, style): (Rect, QuadStyle),
) -> QuadId {
    match under {
        Some(under) => quads.insert_over(under, rect, style),
        None => quads.insert(rect, style),
    }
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
        let is_filled = !element.media.as_deref().is_some_and(Media::is_material);
        let gradient = decoration.as_mut().and_then(|spec| spec.gradient.take());
        let gradient = gradient.filter(|_| is_filled);
        let fill = element.background.take().filter(|_| is_filled);
        let nothing = (0.0, Prop::Fixed(Rgba::TRANSPARENT));
        let (width, border) = std::mem::replace(&mut element.border, nothing);
        let has_box = is_hit || gradient.is_some() || fill.is_some() || width > 0.0;
        let (border, borders) = border.split(Rgba::TRANSPARENT);
        let radii = element.radii;
        let round = |style: QuadStyle| style.with_radii(radii);
        let line = QuadStyle::fill(Rgba::TRANSPARENT).border(width, border);
        let has_line = gradient.is_some() && width > 0.0;
        let (style, gradients, fills) = if let Some(gradient) = gradient {
            let (gradient, gradients) = gradient.split(Gradient::default());
            let style = gradient.style();
            if style.is_ramp()
                && let Some(spec) = decoration.as_mut()
            {
                spec.gradient = Some(Prop::Fixed(gradient));
            }
            (style, gradients, None)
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

impl Boxes {
    pub(super) fn border_to_change(&mut self, node: usize) -> Option<&mut QuadStyle> {
        let (_, line) = self.decorations.get_mut(&node)?.border.as_mut()?;
        self.changed_decorations.push(node);
        Some(line)
    }

    pub(super) fn add_border(&mut self, layer: LayerId, node: usize, line: (QuadId, QuadStyle)) {
        let trim = self.decorations.entry(node).or_insert(Decoration {
            layer,
            ramp: None,
            shadow: None,
            border: None,
            edges: Vec::new(),
        });
        trim.border = Some(line);
    }

    #[inline]
    pub(super) fn shown_style(&self, scene: &mut Scene, node: usize) -> QuadStyle {
        let style = self.styles[node];
        if style.is_ramp() {
            self.ramp_style(scene, node, style)
        } else {
            style
        }
    }

    #[cold]
    fn ramp_style(&self, scene: &mut Scene, node: usize, style: QuadStyle) -> QuadStyle {
        let trim = self.decorations.get(&node);
        let ramp = trim.and_then(|trim| trim.ramp.as_ref());
        ramp.map_or(style, |ramp| {
            scene.gradient_style(ramp).with_radii(style.radii())
        })
    }
}

impl Host {
    pub(super) fn add_box(&mut self, scene: &mut Scene, pane: usize, node: usize) {
        let layer = self.layer_for(scene, pane);
        self.add_box_in(scene, layer, node);
    }

    pub(super) fn add_box_in(&mut self, scene: &mut Scene, layer: LayerId, node: usize) {
        let style = self.boxes.shown_style(scene, node);
        let quad = self.insert_quad(scene, layer, node, style);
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
        self.add_decorated_box_in(scene, (layer, node), has_box, spec, border, bindings);
    }

    pub(super) fn add_decorated_box_in(
        &mut self,
        scene: &mut Scene,
        (layer, node): (LayerId, usize),
        has_box: bool,
        spec: DecorationSpec,
        border: Option<QuadStyle>,
        bindings: &mut Vec<Binding>,
    ) {
        let shadow = spec.shadow.map(|shadow| {
            let (shadow, read) = shadow.split(Shadow::default());
            bindings.extend(read.map(|read| Binding::Shadow(node, read)));
            let quad = self.paint_quad(scene, layer, node, (Rect::default(), QuadStyle::default()));
            (quad, shadow)
        });
        let ramp = spec.gradient;
        let trim = Decoration {
            layer,
            ramp: ramp.map(|ramp| ramp.split(Gradient::default()).0),
            shadow,
            border: None,
            edges: Vec::new(),
        };
        self.boxes.decorations.insert(node, trim);
        if has_box {
            self.add_box_in(scene, layer, node);
        }
        let border = border.map(|line| (self.insert_quad(scene, layer, node, line), line));
        let edges = self.add_edges(scene, layer, node, spec.edges, bindings);
        if let Some(trim) = self.boxes.decorations.get_mut(&node) {
            (trim.border, trim.edges) = (border, edges);
        }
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
        let own = self.boxes.quads[node].take();
        let trim = self.boxes.decorations.remove(&node);
        let before = trim.as_ref().map(|trim| trim.layer);
        let before = before.or(own.map(|(from, _)| from))?;
        let mut take = |quad: QuadId| {
            let looks = scene[before].quads.remove(quad).unwrap_or_default();
            (looks, self.boxes.by_quad.remove(&(before, quad)))
        };
        let own = own.map(|(_, quad)| take(quad));
        let trim = trim.map(|mut trim| {
            let shadow = trim.shadow.map(|(quad, _)| take(quad));
            let borders: Vec<_> = trim.borders_mut().map(|quad| take(*quad)).collect();
            (trim, shadow, borders)
        });
        let mut under = self.quad_around(node, layer);
        let mut paint = |(looks, hit): ((Rect, QuadStyle), Option<usize>)| {
            let quad = paint_over(&mut scene[layer].quads, under, looks);
            if let Some(node) = hit {
                self.boxes.by_quad.insert((layer, quad), node);
            }
            under = Some(quad);
            quad
        };
        let shadow = trim.as_ref().and_then(|(_, shadow, _)| *shadow);
        let shadow = shadow.map(&mut paint);
        self.boxes.quads[node] = own.map(|own| (layer, paint(own)));
        if let Some((mut trim, _, borders)) = trim {
            trim.layer = layer;
            if let (Some((old, _)), Some(quad)) = (&mut trim.shadow, shadow) {
                *old = quad;
            }
            for (old, looks) in trim.borders_mut().zip(borders) {
                *old = paint(looks);
            }
            self.boxes.decorations.insert(node, trim);
        }
        Some(before)
    }

    fn top_quad(&self, node: usize, layer: LayerId) -> Option<QuadId> {
        let trim = self.nodes.noted[node].then(|| self.boxes.decorations.get(&node));
        let trim = trim.flatten().filter(|trim| trim.layer == layer);
        let own = self.boxes.quads[node].filter(|(own, _)| *own == layer);
        let line = trim.and_then(Decoration::last_border);
        let shadow = trim.and_then(|trim| trim.shadow);
        line.or(own.map(|(_, quad)| quad))
            .or(shadow.map(|(quad, _)| quad))
    }

    pub(super) fn layer_of_quads(&self, node: usize) -> Option<LayerId> {
        let trim = self.nodes.noted[node].then(|| self.boxes.decorations.get(&node));
        let own = self.boxes.quads[node].map(|(layer, _)| layer);
        own.or_else(|| Some(trim.flatten()?.layer))
    }

    pub(super) fn has_shadow(&self, node: usize) -> bool {
        let trim = self.boxes.decorations.get(&node);
        trim.is_some_and(|trim| trim.shadow.is_some())
    }

    pub(super) fn lowest_quad(&self, node: usize, layer: LayerId) -> Option<QuadId> {
        let trim = self.nodes.noted[node].then(|| self.boxes.decorations.get(&node));
        let trim = trim.flatten().filter(|trim| trim.layer == layer);
        let shadow = trim.and_then(|trim| trim.shadow).map(|(quad, _)| quad);
        let own = self.boxes.quads[node].filter(|(own, _)| *own == layer);
        shadow.or(own.map(|(_, quad)| quad))
    }

    pub(super) fn quad_around(&self, node: usize, layer: LayerId) -> Option<QuadId> {
        let around = self.nodes.tree.parent(node);
        around.and_then(|around| self.quad_under(around, layer))
    }

    // What is painted in an element goes over the topmost quad of it and of those around it.
    pub(super) fn quad_under(&self, node: usize, layer: LayerId) -> Option<QuadId> {
        let mut around = self.ancestors(Some(node));
        around.find_map(|node| self.top_quad(node, layer))
    }

    fn paint_quad(
        &self,
        scene: &mut Scene,
        layer: LayerId,
        node: usize,
        looks: (Rect, QuadStyle),
    ) -> QuadId {
        let quads = &mut scene[layer].quads;
        let under = (quads.has_free_slots()).then(|| self.quad_under(node, layer));
        paint_over(quads, under.flatten(), looks)
    }

    pub(super) fn insert_quad(
        &mut self,
        scene: &mut Scene,
        layer: LayerId,
        node: usize,
        style: QuadStyle,
    ) -> QuadId {
        let quad = self.paint_quad(scene, layer, node, (Rect::default(), style));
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
            bindings.extend(read.map(|read| Binding::Color(node, ColorOf::Edge(at), read)));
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
        let next = gradient.style().with_radii(style.radii());
        let mut is_other = std::mem::replace(style, next) != next;
        if next.is_ramp()
            && let Some(trim) = self.boxes.decorations.get_mut(&node)
        {
            is_other |= trim.ramp.as_ref() != Some(&gradient);
            trim.ramp = Some(gradient);
        }
        if is_other {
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
        let before = self.boxes.styles[node];
        if self.set_outer_border(node, color) || before.kind() != QuadKind::Box {
            return;
        }
        let style = before.border(before.border_width(), color);
        if style != before {
            self.boxes.styles[node] = style;
            self.boxes.changed_styles.push(node);
        }
    }
}
