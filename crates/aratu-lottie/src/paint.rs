//! Turns the layers at a moment into the items of a drawing.

use std::sync::Arc;

use aratu_ui::Rgba;
use aratu_vector::bounds::{Bounds, around, intersection, union};
use aratu_vector::{
    Affine, Cap, Drawing, Gradient, Group, Item, Join, Paint, PathCommand, Point, Shader, Shape,
    Stencil, StencilKind, Stroke, push_rect,
};

use crate::gradients;
use crate::model::{Ink, Line, Mask, MaskMode, Merge, Style};
use crate::shapes::{Drawn, Shapes, Styled};
use crate::sprite::Sprite;
use crate::stage::{Inside, MatteNode, Moment, Node, ROOT, Stage};

const EVERYWHERE: f32 = 100_000.0;
const MOST_CORNERS: usize = 400_000;

// Leads from a coordinate space around what is drawn to the units of the drawing.
#[derive(Clone, Copy)]
pub(crate) struct Place {
    pub(crate) within: usize,
    pub(crate) map: Affine,
}

pub(crate) struct Painter<'s> {
    stage: &'s Stage,
    moment: &'s Moment,
    colors: &'s [Rgba],
    gradients: Vec<Gradient>,
    work_left: usize,
    pixels_of_a_unit: f32,
}

fn is_upright(map: &Affine) -> bool {
    let [a, b, c, d, ..] = map.0;
    (b == 0.0 && c == 0.0) || (a == 0.0 && d == 0.0)
}

fn filled(steps: Vec<PathCommand>, map: Affine, opacity: f32) -> Item {
    Item::Shape(Shape {
        steps,
        map,
        stroke: None,
        even_odd: false,
        paint: Paint::Ink,
        opacity,
    })
}

fn everything() -> Item {
    let mut steps = Vec::new();
    let size = [2.0 * EVERYWHERE; 2];
    push_rect([-EVERYWHERE; 2], size, [0.0; 2], &mut steps);
    filled(steps, Affine::default(), 1.0)
}

fn alpha(items: Vec<Item>, is_inverted: bool) -> Stencil {
    Stencil {
        items,
        kind: StencilKind::Alpha,
        is_inverted,
    }
}

fn seen_through(items: Vec<Item>, stencils: Vec<Stencil>) -> Item {
    Item::Group(Group {
        stencils,
        ..Group::new(items)
    })
}

fn fade(mut items: Vec<Item>, opacity: f32) -> Vec<Item> {
    if opacity >= 1.0 || items.is_empty() {
        return items;
    }
    match &mut items[..] {
        [Item::Shape(shape)] => shape.opacity *= opacity,
        [Item::Group(group)] => group.opacity *= opacity,
        _ => {
            return vec![Item::Group(Group {
                opacity,
                ..Group::new(items)
            })];
        }
    }
    items
}

impl<'s> Painter<'s> {
    pub(crate) fn new(stage: &'s Stage, moment: &'s Moment, colors: &'s [Rgba]) -> Self {
        Self {
            stage,
            moment,
            colors,
            gradients: Vec::new(),
            work_left: MOST_CORNERS,
            pixels_of_a_unit: 1.0,
        }
    }

    pub(crate) fn at_density(self, density: f32) -> Self {
        Self {
            pixels_of_a_unit: density,
            ..self
        }
    }

    pub(crate) fn work(&self) -> usize {
        MOST_CORNERS - self.work_left
    }

    pub(crate) fn bounds(&mut self, nodes: &[Node], within: usize) -> Option<Bounds> {
        let map = Affine::default();
        let items = self.nodes(nodes, Place { within, map }).into_iter();
        items.filter_map(|item| item.bounds(&map)).reduce(union)
    }

    pub(crate) fn bounds_of(&mut self, sprite: &Sprite) -> Option<Bounds> {
        let map = Affine::default();
        let items = self.sprite(sprite, map).into_iter();
        items.filter_map(|item| item.bounds(&map)).reduce(union)
    }

    pub(crate) fn bounds_of_all(&mut self, sprites: &[Sprite]) -> Option<Bounds> {
        let map = Affine::default();
        let items = self.all(sprites, map).into_iter();
        let bounds = items.filter_map(|item| item.bounds(&map)).reduce(union)?;
        intersection(bounds, [[0.0; 2], self.stage.movie.size])
    }

    pub(crate) fn finish(self, items: Vec<Item>, size: Point) -> Drawing {
        Drawing {
            origin: [0.0; 2],
            size,
            items,
            gradients: self.gradients,
        }
    }

    // Without its veil and its clip, which are up to the caller.
    pub(crate) fn sprite(&mut self, sprite: &Sprite, map: Affine) -> Vec<Item> {
        let within = sprite.space;
        self.unveiled(sprite, Place { within, map })
    }

    pub(crate) fn all(&mut self, sprites: &[Sprite], map: Affine) -> Vec<Item> {
        let mut all = Vec::new();
        for sprite in sprites {
            let items = self.unveiled(sprite, Place { within: ROOT, map });
            let items = cut_at(items, sprite.clip, &map);
            all.extend(fade(
                items,
                self.stage.opacity(self.moment, sprite.veil.as_ref()),
            ));
        }
        all
    }

    fn unveiled(&mut self, sprite: &Sprite, place: Place) -> Vec<Item> {
        if sprite.veil.is_none() {
            return self.nodes(&sprite.nodes, place);
        }
        let nodes = sprite.nodes.iter();
        nodes.flat_map(|node| self.bare(node, place)).collect()
    }

    pub(crate) fn nodes(&mut self, nodes: &[Node], place: Place) -> Vec<Item> {
        nodes
            .iter()
            .flat_map(|node| self.node(node, place))
            .collect()
    }

    fn node(&mut self, node: &Node, place: Place) -> Vec<Item> {
        let opacity = self.stage.product(self.moment, &node.shown, &node.fades);
        if opacity <= 0.0 {
            return Vec::new();
        }
        fade(self.bare(node, place), opacity)
    }

    fn bare(&mut self, node: &Node, place: Place) -> Vec<Item> {
        let map = self.stage.map(self.moment, node.space, place.within);
        let map = place.map.after(&map);
        let items = match &node.inside {
            Inside::Shapes(shapes) => self.shapes(node, *shapes, &map),
            Inside::Picture(picture) => self.picture(*picture, map),
            Inside::Nodes(nodes, size) => cut_to(self.nodes(nodes, place), *size, &map),
        };
        let items = self.masked(node, items, &map);
        let items = match &node.matte {
            Some(matte) => self.matted(items, matte, place),
            None => items,
        };
        cut_at(items, node.cut, &place.map)
    }

    fn matted(&mut self, items: Vec<Item>, matte: &MatteNode, place: Place) -> Vec<Item> {
        if items.is_empty() {
            return items;
        }
        let shape = self.node(&matte.node, place);
        if shape.is_empty() {
            return if matte.is_inverted { items } else { Vec::new() };
        }
        let stencil = Stencil {
            items: shape,
            kind: if matte.is_by_light {
                StencilKind::Luminance
            } else {
                StencilKind::Alpha
            },
            is_inverted: matte.is_inverted,
        };
        vec![seen_through(items, vec![stencil])]
    }

    fn picture(&mut self, picture: usize, map: Affine) -> Vec<Item> {
        let Some(picture) = &self.stage.movie.pictures[picture] else {
            return Vec::new();
        };
        let own = picture.levels[0].size.map(|side| side as f32);
        let by = (picture.size[0] / own[0]).min(picture.size[1] / own[1]);
        let corner = [0, 1].map(|side| (picture.size[side] - own[side] * by) / 2.0);
        let [across, down] = map.stretch();
        let pixels_of_a_texel = by * across.max(down) * self.pixels_of_a_unit;
        let halvings = (-pixels_of_a_texel.log2()).max(0.0) as usize;
        let halvings = halvings.min(picture.levels.len() - 1);
        let level = &picture.levels[halvings];
        let of_a_texel = by * (1_u32 << halvings) as f32;
        let paint = self.gradient(Gradient {
            shader: Shader::Picture {
                size: level.size,
                texels: Arc::clone(&level.texels),
            },
            map: Affine([of_a_texel, 0.0, 0.0, of_a_texel, corner[0], corner[1]]),
            of_box: false,
        });
        let mut steps = Vec::new();
        push_rect(corner, own.map(|side| side * by), [0.0; 2], &mut steps);
        let Some(paint) = paint else {
            return Vec::new();
        };
        vec![Item::Shape(Shape {
            steps,
            map,
            stroke: None,
            even_odd: false,
            paint,
            opacity: 1.0,
        })]
    }

    fn gradient(&mut self, gradient: Gradient) -> Option<Paint> {
        let index = u16::try_from(self.gradients.len()).ok()?;
        self.gradients.push(gradient);
        Some(Paint::Gradient(index))
    }

    fn masked(&mut self, node: &Node, items: Vec<Item>, map: &Affine) -> Vec<Item> {
        let Some(masks) = node.masks.filter(|_| !items.is_empty()) else {
            return items;
        };
        let time = self.moment.times[node.clock];
        let mut stencils: Vec<Stencil> = Vec::new();
        for mask in &self.stage.movie.masks[masks] {
            let covered = mask_items(mask, time, map);
            let is_first = stencils.is_empty();
            match mask.mode {
                MaskMode::Add if is_first => stencils.push(alpha(covered, false)),
                MaskMode::Intersect => stencils.push(alpha(covered, false)),
                MaskMode::Subtract => stencils.push(alpha(covered, true)),
                MaskMode::Difference if is_first => stencils.push(alpha(covered, false)),
                MaskMode::Add => {
                    let mut all = joined(std::mem::take(&mut stencils));
                    all.extend(covered);
                    stencils.push(alpha(all, false));
                }
                MaskMode::Difference => {
                    let before = joined(std::mem::take(&mut stencils));
                    let apart = [(&before, &covered), (&covered, &before)];
                    let apart = apart.map(|(shown, hidden)| {
                        seen_through(shown.clone(), vec![alpha(hidden.clone(), true)])
                    });
                    stencils.push(alpha(apart.into(), false));
                }
            }
        }
        if stencils.is_empty() {
            return items;
        }
        vec![seen_through(items, stencils)]
    }

    fn shapes(&mut self, node: &Node, shapes: usize, map: &Affine) -> Vec<Item> {
        let time = self.moment.times[node.clock];
        let mut read = Shapes::new(self.stage, time, self.work_left);
        let drawn = read.list(shapes, node.rule);
        self.work_left = read.work_left;
        let mut items = Vec::new();
        self.draw(&read, &drawn, map, &mut items);
        items
    }

    fn draw(&mut self, read: &Shapes, drawn: &[Drawn], map: &Affine, items: &mut Vec<Item>) {
        for drawn in drawn.iter().rev() {
            match drawn {
                Drawn::Styled(styled) => items.extend(self.styled(read, styled, map)),
                Drawn::Group(inside, opacity) => {
                    let mut group = Vec::new();
                    self.draw(read, inside, map, &mut group);
                    items.extend(fade(group, *opacity));
                }
            }
        }
    }

    fn styled(&mut self, read: &Shapes, styled: &Styled, map: &Affine) -> Option<Item> {
        let (style, time) = (styled.style, read.time());
        let opacity = styled.opacity * style.opacity.value(time).clamp(0.0, 1.0);
        let stroke = match &style.line {
            Some(line) => Some(stroke_of(line, time)?),
            None => None,
        };
        if opacity <= 0.0 {
            return None;
        }
        let outlines = read.outlines[styled.outlines.clone()].iter();
        let work = outlines.map(crate::shapes::Outline::work).sum();
        self.work_left = self.work_left.checked_sub(work)?;
        let back = styled.map.inverse()?;
        let steps_of = |range: std::ops::Range<usize>| {
            let mut steps = Vec::new();
            for outline in &read.outlines[range] {
                let to_style = if outline.map == styled.map {
                    Affine::default()
                } else {
                    back.after(&outline.map)
                };
                outline
                    .paths()
                    .for_each(|path| path.draw(&to_style, &mut steps));
            }
            steps
        };
        let merge = read.merge_of(&styled.outlines).filter(|_| stroke.is_none());
        let parted = matches!(merge, Some(Merge::Subtract | Merge::Intersect));
        let first = styled.outlines.start;
        let shown = if parted {
            first..(first + 1).min(styled.outlines.end)
        } else {
            styled.outlines.clone()
        };
        let steps = steps_of(shown);
        if steps.is_empty() {
            return None;
        }
        let (paint, share) = self.ink(style, styled, time)?;
        let there = map.after(&styled.map);
        let shape = Item::Shape(Shape {
            steps,
            map: there,
            stroke,
            even_odd: style.is_even_odd || merge == Some(Merge::Exclude),
            paint,
            opacity: opacity * share,
        });
        if !parted {
            return Some(shape);
        }
        let others = (first + 1..styled.outlines.end).map(|at| {
            let steps = steps_of(at..at + 1);
            alpha(
                vec![filled(steps, there, 1.0)],
                merge == Some(Merge::Subtract),
            )
        });
        Some(seen_through(vec![shape], others.collect()))
    }

    fn ink(&mut self, style: &Style, styled: &Styled, time: f32) -> Option<(Paint, f32)> {
        if let Some(rule) = styled.rule {
            let color = self.colors.get(rule).copied().unwrap_or(Rgba::BLACK);
            let Rgba([red, green, blue, alpha]) = color;
            return Some((Paint::Color([red, green, blue]), f32::from(alpha) / 255.0));
        }
        match &style.ink {
            Ink::Color(color) => {
                let color = color
                    .value(time)
                    .map(|channel| (channel * 255.0 + 0.5) as u8);
                Some((Paint::Color(color), 1.0))
            }
            Ink::Gradient(gradient) => {
                let paint = self.gradient(gradients::at(gradient, time)?)?;
                Some((paint, 1.0))
            }
        }
    }
}

fn stroke_of(line: &Line, time: f32) -> Option<Stroke> {
    let width = line.width.value(time);
    if width <= 0.0 {
        return None;
    }
    let dashes: Vec<f32> = line
        .dashes
        .iter()
        .map(|dash| dash.value(time).max(0.0))
        .collect();
    let is_solid = dashes.iter().sum::<f32>() <= 0.0;
    Some(Stroke {
        width,
        cap: line.cap,
        join: line.join,
        miter: line.miter.value(time).max(1.0),
        dashes: if is_solid { Vec::new() } else { dashes },
        dash_offset: line.dash_offset.value(time),
    })
}

fn cut_to(items: Vec<Item>, size: Point, map: &Affine) -> Vec<Item> {
    if items.is_empty() {
        return items;
    }
    let mut steps = Vec::new();
    push_rect([0.0; 2], size, [0.0; 2], &mut steps);
    if !is_upright(map) {
        let inside = alpha(vec![filled(steps, *map, 1.0)], false);
        return vec![seen_through(items, vec![inside])];
    }
    cut_at(items, Some([[0.0; 2], size]), map)
}

// Only for a map without rotation and skew.
fn cut_at(items: Vec<Item>, cut: Option<Bounds>, map: &Affine) -> Vec<Item> {
    let Some(cut) = cut.filter(|_| !items.is_empty()) else {
        return items;
    };
    let area = around(cut.map(|corner| map.apply(corner)));
    vec![Item::Group(Group {
        area,
        ..Group::new(items)
    })]
}

fn joined(stencils: Vec<Stencil>) -> Vec<Item> {
    match <[Stencil; 1]>::try_from(stencils) {
        Ok([only]) if !only.is_inverted => only.items,
        Ok([only]) => vec![seen_through(vec![everything()], vec![only])],
        Err(several) => vec![seen_through(vec![everything()], several)],
    }
}

fn mask_items(mask: &Mask, time: f32, map: &Affine) -> Vec<Item> {
    let opacity = mask.opacity.value(time).clamp(0.0, 1.0);
    let mut steps = Vec::new();
    mask.outline.at(time).draw(&Affine::default(), &mut steps);
    let growth = mask.growth.value(time);
    let mut inside = vec![filled(steps.clone(), *map, 1.0)];
    if growth != 0.0 {
        let edge = Item::Shape(Shape {
            steps,
            map: *map,
            stroke: Some(Stroke {
                cap: Cap::Round,
                join: Join::Round,
                ..Stroke::new(2.0 * growth.abs())
            }),
            even_odd: false,
            paint: Paint::Ink,
            opacity: 1.0,
        });
        if growth > 0.0 {
            inside.push(edge);
        } else {
            inside = vec![seen_through(inside, vec![alpha(vec![edge], true)])];
        }
    }
    if mask.is_inverted {
        inside = vec![seen_through(vec![everything()], vec![alpha(inside, true)])];
    }
    fade(inside, opacity)
}
