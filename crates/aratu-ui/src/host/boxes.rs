//! The quads of an element: its box, its shadow and its edges.

use aratu_scene::{Gradient, LayerId, LazyStore, QuadId, QuadKind, QuadStyle, Rect, Rgba, Scene};
use aratu_shell::Insets;
use smallvec::SmallVec;

use super::Host;
use super::bindings::{Binding, ColorOf};
use super::by_node::ByNode;
use super::flush::snap_from;
use super::mirror::mirrored_in;
use super::panes::Seal;
use super::quad_owners::QuadOwners;
use super::shadows::{Cast, sort_as_painted, style_of_cast};
use crate::element::Element;
use crate::element::decoration::{CastBy, DecorationSpec, Shadow};
use crate::element::media::Media;
use crate::element::props::Prop;

pub(super) struct Decoration {
    pub(super) layer: LayerId,
    ramp: Option<Gradient>,
    pub(super) casts: SmallVec<[Cast; 1]>,
    pub(super) border: Option<(QuadId, QuadStyle)>,
    pub(super) edges: Vec<Edge>,
}

impl Decoration {
    fn new(layer: LayerId) -> Self {
        Self {
            layer,
            ramp: None,
            casts: SmallVec::new(),
            border: None,
            edges: Vec::new(),
        }
    }

    pub(super) fn casts_by(&self, by: CastBy) -> impl Iterator<Item = &Cast> + Clone {
        self.casts.iter().filter(move |cast| cast.by == by)
    }

    fn quads_as_painted<'a>(
        &'a mut self,
        own: Option<&'a mut QuadId>,
    ) -> impl Iterator<Item = &'a mut QuadId> {
        let [hole, shape] = [CastBy::Hole, CastBy::Shape]
            .map(|by| (self.casts).partition_point(|cast| cast.by < by));
        let (by_box, others) = self.casts.split_at_mut(hole);
        let (by_hole, by_shape) = others.split_at_mut(shape - hole);
        let [by_box, by_hole, by_shape] =
            [by_box, by_hole, by_shape].map(|casts| casts.iter_mut().map(|cast| &mut cast.quad));
        let border = self.border.iter_mut().map(|(quad, _)| quad);
        let edges = self.edges.iter_mut().flat_map(|edge| &mut edge.sides);
        let inside = by_hole.chain(border).chain(edges.flatten());
        by_box.chain(own).chain(inside).chain(by_shape)
    }

    pub(super) fn border_widths(&self) -> impl Iterator<Item = Insets> + '_ {
        let border = self.border.iter();
        let border = border.map(|(_, style)| Insets::all(style.border_width()));
        border.chain(self.edges.iter().map(|edge| edge.widths))
    }

    fn borders(&self) -> impl Iterator<Item = QuadId> + '_ {
        let border = self.border.iter().map(|(quad, _)| *quad);
        border.chain(self.edges.iter().flat_map(|edge| edge.sides).flatten())
    }
}

pub(super) struct Edge {
    widths: Insets,
    color: Rgba,
    sides: [Option<QuadId>; 4],
}

impl Edge {
    fn new(widths: Insets, color: Rgba, pile: &mut Pile<'_>) -> Self {
        let sides = [widths.top, widths.right, widths.bottom, widths.left];
        let style = QuadStyle::fill(color);
        Self {
            widths,
            color,
            sides: sides.map(|width| (width > 0.0).then(|| pile.add(style))),
        }
    }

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

// Quads that are painted one over the other, the first of them over the box around it.
struct Pile<'a> {
    quads: &'a mut LazyStore<QuadStyle>,
    has_free_slots: bool,
    under: Option<QuadId>,
}

impl<'a> Pile<'a> {
    fn new(quads: &'a mut LazyStore<QuadStyle>, around: Option<Option<QuadId>>) -> Self {
        Self {
            quads,
            has_free_slots: around.is_some(),
            under: around.flatten(),
        }
    }

    fn add(&mut self, style: QuadStyle) -> QuadId {
        self.add_as((Rect::default(), style))
    }

    fn add_as(&mut self, looks: (Rect, QuadStyle)) -> QuadId {
        let quad = paint_over(self.quads, self.under, looks);
        if self.has_free_slots {
            self.under = Some(quad);
        }
        quad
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
    pub(super) fn take_from<const IS_PLAIN: bool>(element: &mut Element, is_hit: bool) -> Self {
        let mut decoration = None;
        let mut is_material = false;
        if !IS_PLAIN {
            decoration = element.decoration.take();
            is_material = element.media.as_deref().is_some_and(Media::is_material);
        }
        let gradient = decoration.as_mut().and_then(|spec| spec.gradient.take());
        let gradient = gradient.filter(|_| !is_material);
        let mut fill = element.background.take();
        if is_material && let Some(Media::Material(spec)) = element.media.as_deref_mut() {
            spec.ground = fill.take();
        }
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
    pub(super) by_quad: QuadOwners,
    pub(super) decorations: ByNode<Decoration>,
    pub(super) changed_styles: Vec<usize>,
    pub(super) changed_decorations: Vec<usize>,
}

impl Boxes {
    pub(super) fn has_edges(&self, node: usize) -> bool {
        let trim = self.decorations.get(node);
        trim.is_some_and(|trim| !trim.edges.is_empty())
    }

    pub(super) fn border_to_change(&mut self, node: usize) -> Option<&mut QuadStyle> {
        let (_, line) = self.decorations.get_mut(node)?.border.as_mut()?;
        self.changed_decorations.push(node);
        Some(line)
    }

    pub(super) fn add_border(&mut self, layer: LayerId, node: usize, line: (QuadId, QuadStyle)) {
        let make = || Decoration::new(layer);
        let trim = self.decorations.get_or_insert_with(node, make);
        trim.border = Some(line);
    }

    #[inline]
    pub(super) fn shown_style(&self, scene: &mut Scene, node: usize) -> QuadStyle {
        let style = &self.styles[node];
        if style.is_ramp() {
            self.ramp_style(scene, node, *style)
        } else {
            *style
        }
    }

    pub(super) fn ramp_of(&self, node: usize) -> Option<&Gradient> {
        self.decorations.get(node)?.ramp.as_ref()
    }

    #[cold]
    fn ramp_style(&self, scene: &mut Scene, node: usize, style: QuadStyle) -> QuadStyle {
        self.ramp_of(node).map_or(style, |ramp| {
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
        let layer = if spec.shadows.is_empty() {
            self.layer_for(scene, pane)
        } else {
            self.layer_under(scene, pane, Seal::UnlessItSpreads)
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
        let DecorationSpec {
            gradient,
            mut shadows,
            edges,
        } = spec;
        sort_as_painted(&mut shadows);
        let mut trim = Decoration::new(layer);
        trim.ramp = gradient.map(|ramp| ramp.split(Gradient::default()).0);
        let style = self.boxes.styles[node];
        let radii = style.radii();
        let own = has_box.then(|| match &trim.ramp {
            Some(ramp) if style.is_ramp() => scene.gradient_style(ramp).with_radii(radii),
            _ => style,
        });
        let around = (scene[layer].quads.has_free_slots()).then(|| self.quad_around(node, layer));
        let mut pile = Pile::new(&mut scene[layer].quads, around);
        let [hole, shape] = [CastBy::Hole, CastBy::Shape]
            .map(|by| shadows.partition_point(|(other, _)| *other < by));
        let mut shadows = shadows.into_iter().enumerate();
        let mut cast = |(at, (by, shadow)): (usize, (CastBy, Prop<Shadow>)),
                        pile: &mut Pile<'_>,
                        bindings: &mut Vec<Binding>| {
            let (shadow, read) = shadow.split(Shadow::default());
            if let Some(read) = read {
                bindings.push(Binding::Shadow((node, at), read));
            }
            let quad = pile.add(style_of_cast(by, shadow, radii));
            trim.casts.push(Cast { quad, by, shadow });
        };
        for shadow in shadows.by_ref().take(hole) {
            cast(shadow, &mut pile, bindings);
        }
        if let Some(style) = own {
            let quad = pile.add(style);
            self.boxes.quads[node] = Some((layer, quad));
            self.boxes.by_quad.insert((layer, quad), node);
        }
        for shadow in shadows.by_ref().take(shape - hole) {
            cast(shadow, &mut pile, bindings);
        }
        let line = border.map(|line| (pile.add(line), line));
        let mut lines = Vec::new();
        for (at, (widths, color)) in edges.into_iter().enumerate() {
            let (color, read) = color.split(Rgba::TRANSPARENT);
            bindings.extend(read.map(|read| Binding::Color(node, ColorOf::Edge(at), read)));
            lines.push(Edge::new(widths, color, &mut pile));
        }
        for shadow in shadows {
            cast(shadow, &mut pile, bindings);
        }
        (trim.border, trim.edges) = (line, lines);
        for quad in trim.borders() {
            self.boxes.by_quad.insert((layer, quad), node);
        }
        self.boxes.decorations.insert(node, trim);
    }

    pub(super) fn remove_box(&mut self, scene: &mut Scene, node: usize) -> Option<LayerId> {
        let trim = self.boxes.decorations.get(node).map(|trim| trim.layer);
        let Some((layer, quad)) = self.boxes.quads[node].take() else {
            return trim;
        };
        scene[layer].quads.remove(quad);
        self.boxes.by_quad.remove((layer, quad));
        Some(layer)
    }

    pub(super) fn move_box(
        &mut self,
        scene: &mut Scene,
        node: usize,
        layer: LayerId,
    ) -> Option<LayerId> {
        let mut own = self.boxes.quads[node].take();
        let mut trim = self.boxes.decorations.remove(node);
        let before = trim.as_ref().map(|trim| trim.layer);
        let before = before.or(own.map(|(from, _)| from))?;
        let mut quads: SmallVec<[&mut QuadId; 4]> = SmallVec::new();
        let own_quad = own.as_mut().map(|(_, quad)| quad);
        match &mut trim {
            Some(trim) => quads.extend(trim.quads_as_painted(own_quad)),
            None => quads.extend(own_quad),
        }
        let by_quad = &mut self.boxes.by_quad;
        let taken = quads.iter().map(|quad| {
            let looks = scene[before].quads.remove(**quad).unwrap_or_default();
            (looks, by_quad.remove((before, **quad)))
        });
        let taken: SmallVec<[_; 4]> = taken.collect();
        let around = self.quad_around(node, layer);
        let mut pile = Pile::new(&mut scene[layer].quads, Some(around));
        for (quad, (looks, hit)) in quads.into_iter().zip(taken) {
            *quad = pile.add_as(looks);
            if let Some(node) = hit {
                self.boxes.by_quad.insert((layer, *quad), node);
            }
        }
        self.boxes.quads[node] = own.map(|(_, quad)| (layer, quad));
        if let Some(mut trim) = trim {
            trim.layer = layer;
            self.boxes.decorations.insert(node, trim);
        }
        Some(before)
    }

    fn top_quad(&self, node: usize, layer: LayerId) -> Option<QuadId> {
        let trim = self.boxes.decorations.get(node);
        let trim = trim.filter(|trim| trim.layer == layer);
        let own = self.boxes.quads[node].filter(|(own, _)| *own == layer);
        let own = own.map(|(_, quad)| quad);
        let Some(trim) = trim else {
            return own;
        };
        let last = trim.casts.last();
        let last_by = |by: CastBy| last.filter(|cast| cast.by == by).map(|cast| cast.quad);
        let by_shape = last_by(CastBy::Shape);
        let over_the_box = by_shape.or_else(|| trim.borders().last().or(last_by(CastBy::Hole)));
        over_the_box.or(own).or(last_by(CastBy::Box))
    }

    pub(super) fn layer_of_quads(&self, node: usize) -> Option<LayerId> {
        let own = self.boxes.quads[node].map(|(layer, _)| layer);
        own.or_else(|| Some(self.boxes.decorations.get(node)?.layer))
    }

    pub(super) fn lowest_quad(&self, node: usize, layer: LayerId) -> Option<QuadId> {
        let trim = self.boxes.decorations.get(node);
        let trim = trim.filter(|trim| trim.layer == layer);
        let own = self.boxes.quads[node].filter(|(own, _)| *own == layer);
        let own = own.map(|(_, quad)| quad);
        let Some(trim) = trim else {
            return own;
        };
        let first = trim.casts.first();
        let first_by = |by: CastBy| first.filter(|cast| cast.by == by).map(|cast| cast.quad);
        let lowest = first_by(CastBy::Box).or(own).or(first_by(CastBy::Hole));
        lowest.or_else(|| trim.borders().next().or(first_by(CastBy::Shape)))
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

    pub(super) fn paint_quad(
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

    pub(super) fn place_box(&self, scene: &mut Scene, node: usize, scale: f32) {
        if self.nodes.noted[node]
            && let Some(trim) = self.boxes.decorations.get(node)
        {
            self.place_decorated_box(scene, (node, trim), scale);
        } else if let Some((layer, quad)) = self.boxes.quads[node] {
            let rect = self.rect_in(layer, node, scale);
            scene[layer].quads.set_rect(quad, rect);
        }
    }

    fn rect_in(&self, layer: LayerId, node: usize, scale: f32) -> Rect {
        snap_from(self.panes.corner_of(layer), self.nodes.frames[node], scale)
    }

    #[inline(never)]
    fn place_decorated_box(
        &self,
        scene: &mut Scene,
        (node, trim): (usize, &Decoration),
        scale: f32,
    ) {
        let rect = self.rect_in(trim.layer, node, scale);
        let quads = &mut scene[trim.layer].quads;
        if let Some((_, quad)) = self.boxes.quads[node] {
            quads.set_rect(quad, rect);
        }
        for cast in &trim.casts {
            match cast.by {
                CastBy::Box => {
                    quads.set_rect(cast.quad, cast.outside_of(rect));
                }
                CastBy::Hole => {
                    let (hole, radii) = self.inside_of_border(node, rect);
                    quads.set_rect(cast.quad, hole);
                    quads.set_style(cast.quad, cast.style(radii));
                }
                CastBy::Shape => break,
            }
        }
        if let Some((quad, _)) = trim.border {
            quads.set_rect(quad, rect);
        }
        let is_mirrored = self.is_mirrored(node);
        for edge in &trim.edges {
            for (side, line) in edge.sides.iter().zip(edge.boxes(rect, scale)) {
                let line = if is_mirrored {
                    mirrored_in(rect, line)
                } else {
                    line
                };
                if let Some(quad) = *side {
                    quads.set_rect(quad, line);
                }
            }
        }
    }

    pub(super) fn repaint_decoration(&self, scene: &mut Scene, node: usize) {
        let Some(trim) = self.boxes.decorations.get(node) else {
            return;
        };
        let (radii, is_mirrored) = (self.radii_of(node), self.is_mirrored(node));
        let quads = &mut scene[trim.layer].quads;
        for cast in trim.casts_by(CastBy::Box) {
            quads.set_style(cast.quad, cast.style(radii));
        }
        if let Some((quad, style)) = trim.border {
            let style = if is_mirrored { style.mirrored() } else { style };
            quads.set_style(quad, style);
        }
        for edge in &trim.edges {
            for quad in edge.sides.into_iter().flatten() {
                quads.set_style(quad, QuadStyle::fill(edge.color));
            }
        }
    }

    pub(super) fn remove_decoration(&mut self, scene: &mut Scene, node: usize) {
        let Some(mut trim) = self.boxes.decorations.remove(node) else {
            return;
        };
        let layer = trim.layer;
        for quad in trim.quads_as_painted(None) {
            scene[layer].quads.remove(*quad);
            self.boxes.by_quad.remove((layer, *quad));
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

    // What is in a picture is clipped along the picture until its box shows.
    #[inline]
    fn restyled(&mut self, node: usize) {
        self.boxes.changed_styles.push(node);
        if self.pictures.of_node.has(node) {
            self.corners_or_border_changed(node);
        }
    }

    pub(super) fn set_gradient(&mut self, node: usize, gradient: Gradient) {
        let style = &mut self.boxes.styles[node];
        let next = gradient.style().with_radii(style.radii());
        let mut is_other = std::mem::replace(style, next) != next;
        if next.is_ramp()
            && let Some(trim) = self.boxes.decorations.get_mut(node)
        {
            is_other |= trim.ramp.as_ref() != Some(&gradient);
            trim.ramp = Some(gradient);
        }
        if is_other {
            self.restyled(node);
        }
    }

    pub(super) fn set_edge(&mut self, node: usize, at: usize, color: Rgba) {
        let trim = self.boxes.decorations.get_mut(node);
        if let Some(edge) = trim.and_then(|trim| trim.edges.get_mut(at))
            && edge.color != color
        {
            edge.color = color;
            self.boxes.changed_decorations.push(node);
        }
    }

    pub(super) fn set_outer_border(&mut self, node: usize, color: Rgba) -> bool {
        let trim = self.boxes.decorations.get_mut(node);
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
            self.restyled(node);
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
            self.restyled(node);
            if self.nodes.noted[node] && self.native_views.is_material(node) {
                self.boxes.changed_decorations.push(node);
            }
        }
    }
}
