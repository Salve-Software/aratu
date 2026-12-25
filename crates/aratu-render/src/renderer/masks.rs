//! What is seen through masks. Where the shape of one is opaque its content goes straight to the
//! window. For the rest the shape is drawn in a canvas and the content in another, which the first
//! then cuts, and the window gets the result as one picture.

use aratu_scene::{MaskPart, Masking, Rect};

use super::{DrawnLayer, GpuMemory, Retired};
use crate::box_plan::keeps_occlusion;
use crate::{Gpu, TexelFormat, Viewport};

const SIDE_STEP: u32 = 64;
const MOST_ROOM: u32 = 2;
const SMALLEST_SHARE_TO_SPLIT: u64 = 4;
const SAME_EDGE: f32 = 0.01;

pub(super) type Area = [u32; 4];

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Layer(u32),
    Within(Area, Vec<Step>),
    Masked(usize),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct CanvasPart {
    pub(super) area: Area,
    pub(super) at: [u32; 2],
}

pub(super) struct Masked {
    pub(super) parts: Vec<CanvasPart>,
    pub(super) shape: Vec<Step>,
    pub(super) content: Vec<Step>,
}

// Each one comes after those that are inside of it.
pub(super) struct Masks<'a, C> {
    layers: &'a [DrawnLayer<C>],
    viewport: Viewport,
    pub(super) all: Vec<Masked>,
}

pub(super) fn within([x, y, width, height]: Area, other: Area) -> Option<Area> {
    let [left, top] = [x.max(other[0]), y.max(other[1])];
    let right = (x + width).min(other[0] + other[2]);
    let bottom = (y + height).min(other[1] + other[3]);
    (right > left && bottom > top).then(|| [left, top, right - left, bottom - top])
}

fn pixels([_, _, width, height]: Area) -> u64 {
    u64::from(width) * u64::from(height)
}

fn around([x, y, width, height]: Area, inner: Area) -> impl Iterator<Item = Area> {
    let [left, top, inner_width, inner_height] = inner;
    let [right, bottom] = [left + inner_width, top + inner_height];
    let sides = [
        [x, y, width, top - y],
        [x, bottom, width, y + height - bottom],
        [x, top, left - x, inner_height],
        [right, top, x + width - right, inner_height],
    ];
    sides.into_iter().filter(|side| pixels(*side) > 0)
}

fn one_under_another(areas: impl Iterator<Item = Area>) -> Vec<CanvasPart> {
    let mut top = 0;
    let parts = areas.map(|area| {
        let at = [0, top];
        top += area[3];
        CanvasPart { area, at }
    });
    parts.collect()
}

impl Masked {
    pub(super) fn size(&self) -> [u32; 2] {
        let ends = self
            .parts
            .iter()
            .map(|part| [0, 1].map(|axis| part.at[axis] + part.area[axis + 2]));
        ends.fold([0; 2], |size, end| {
            [size[0].max(end[0]), size[1].max(end[1])]
        })
    }
}

impl<'a, C> Masks<'a, C> {
    pub(super) fn new(layers: &'a [DrawnLayer<C>], viewport: Viewport) -> Self {
        Self {
            layers,
            viewport,
            all: Vec::new(),
        }
    }

    fn part_of(&self, index: u32, outer: Option<MaskPart>) -> Option<MaskPart> {
        let masking = |index: usize| self.layers[index].masking;
        let own: Masking = masking(index as usize);
        own.next_inside(outer, |base| masking(base.index()))
    }

    pub(super) fn steps_of(&mut self, layers: &[u32], outer: Option<MaskPart>) -> Vec<Step> {
        let mut steps = Vec::with_capacity(layers.len());
        let mut rest = layers;
        while let [first, ..] = rest {
            let base_of = |index: &u32| self.part_of(*index, outer).map(|part| part.base);
            let base = base_of(first);
            let end = rest.iter().position(|index| base_of(index) != base);
            let (run, after) = rest.split_at(end.unwrap_or(rest.len()));
            rest = after;
            match base {
                None => steps.extend(run.iter().copied().map(Step::Layer)),
                Some(base) => self.add_masked(&mut steps, (run, outer), base.index()),
            }
        }
        steps
    }

    fn add_masked(
        &mut self,
        steps: &mut Vec<Step>,
        (layers, outer): (&[u32], Option<MaskPart>),
        base: usize,
    ) {
        let is_shape = |index: &u32| {
            let part = self.part_of(*index, outer);
            part.is_some_and(|part| part.is_shape)
        };
        let (shape, content): (Vec<u32>, Vec<u32>) = layers.iter().copied().partition(is_shape);
        let paints = |index: &u32| self.layers[*index as usize].paints();
        let is_seen = [&shape, &content]
            .into_iter()
            .all(|side| side.iter().any(paints));
        let part = self.part_of(layers[0], outer).filter(|_| is_seen);
        let Some((part, area)) = part.zip(self.area_of(base)) else {
            return;
        };
        let side = |is_shape: bool| Some(MaskPart { is_shape, ..part });
        let opaque = self.opaque_part_worth_a_split(&shape, side(true), area);
        let content = self.steps_of(&content, side(false));
        let parts = if let Some(opaque) = opaque {
            steps.push(Step::Within(opaque, content.clone()));
            one_under_another(around(area, opaque))
        } else {
            one_under_another(std::iter::once(area))
        };
        if parts.is_empty() {
            return;
        }
        let shape = self.steps_of(&shape, side(true));
        self.all.push(Masked {
            parts,
            shape,
            content,
        });
        steps.push(Step::Masked(self.all.len() - 1));
    }

    fn area_of(&self, layer: usize) -> Option<Area> {
        let whole = [0, 0, self.viewport.width, self.viewport.height];
        let clip = self.layers[layer].place.clip;
        clip.map_or(Some(whole), |clip| self.viewport.scissor(clip.rect))
    }

    fn opaque_part_worth_a_split(
        &self,
        shape: &[u32],
        side: Option<MaskPart>,
        area: Area,
    ) -> Option<Area> {
        let of_layer = |index: &u32| {
            let (layer, is_whole) = (
                &self.layers[*index as usize],
                self.part_of(*index, side).is_none(),
            );
            let place = &layer.place;
            let box_there = layer
                .opaque
                .filter(|_| is_whole && keeps_occlusion(place))?;
            let [wider, taller] = place.stretch;
            let Rect { x, y, w, h } = box_there;
            let [x, y] = [x + place.offset[0], y + place.offset[1]];
            let there = Rect::new(x, y, w + wider, h + taller);
            let inside = self.pixels_inside(place.transform.bounds(there))?;
            within(within(inside, self.area_of(*index as usize)?)?, area)
        };
        let largest = shape.iter().filter_map(of_layer);
        let largest = largest.max_by_key(|part| pixels(*part))?;
        let is_worth_it = pixels(largest) * SMALLEST_SHARE_TO_SPLIT >= pixels(area);
        is_worth_it.then_some(largest)
    }

    fn pixels_inside(&self, rect: Rect) -> Option<Area> {
        let (scale, limits) = (
            self.viewport.scale,
            [self.viewport.width, self.viewport.height],
        );
        let first = |side: f32| (side * scale - SAME_EDGE).ceil().max(0.0) as u32;
        let end = |side: f32, limit: u32| {
            let end = (side * scale + SAME_EDGE).floor().max(0.0) as u32;
            end.min(limit)
        };
        let [left, top] = [first(rect.x), first(rect.y)];
        let [right, bottom] = [
            end(rect.x + rect.w, limits[0]),
            end(rect.y + rect.h, limits[1]),
        ];
        (right > left && bottom > top).then(|| [left, top, right - left, bottom - top])
    }
}

pub(super) struct Canvas<T> {
    pub(super) texture: T,
    pub(super) size: [u32; 2],
    bytes: u64,
    used: u64,
    is_in_use: bool,
}

// Those of the last frame are for the next one.
pub(super) struct Canvases<T>(Vec<Canvas<T>>);

impl<T> Default for Canvases<T> {
    fn default() -> Self {
        Self(Vec::new())
    }
}

impl<T> Canvases<T> {
    pub(super) fn take<G: Gpu<Texture = T>>(
        &mut self,
        memory: &mut GpuMemory<G>,
        size: [u32; 2],
    ) -> Result<Canvas<T>, G::Error> {
        let used = memory.gpu.next_frame();
        let size = size.map(|side| side.next_multiple_of(SIDE_STEP));
        let fits = |canvas: &Canvas<T>| {
            let sides = canvas.size.iter().zip(size);
            sides.clone().all(|(own, side)| *own >= side)
                && sides.map(|(own, side)| own / side).product::<u32>() < MOST_ROOM
        };
        if let Some(at) = self.0.iter().position(fits) {
            let canvas = self.0.swap_remove(at);
            return Ok(Canvas {
                used,
                is_in_use: true,
                ..canvas
            });
        }
        Ok(Canvas {
            texture: memory.gpu.canvas(size)?,
            size,
            bytes: TexelFormat::Color.bytes(size),
            used,
            is_in_use: true,
        })
    }

    pub(super) fn give_back(&mut self, canvas: Canvas<T>) {
        self.0.push(canvas);
    }

    pub(super) fn drop_unused<G: Gpu<Texture = T>>(&mut self, memory: &mut GpuMemory<G>) {
        let is_unused = |canvas: &mut Canvas<T>| !std::mem::take(&mut canvas.is_in_use);
        for unused in self.0.extract_if(.., is_unused) {
            memory.retire(unused.used, Retired::Texture(unused.texture));
        }
    }

    pub(super) fn clear(&mut self) {
        self.0.clear();
    }

    pub(super) fn bytes(&self) -> u64 {
        self.0.iter().map(|canvas| canvas.bytes).sum()
    }
}
