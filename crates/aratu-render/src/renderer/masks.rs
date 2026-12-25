//! What is seen through masks. Before the window, the shape of each is drawn in a canvas and its
//! content in another, which the first then cuts. The window gets the result as one picture.

use aratu_scene::{MaskPart, Masking};

use super::{DrawnLayer, GpuMemory, Retired};
use crate::{Gpu, TexelFormat, Viewport};

const SIDE_STEP: u32 = 64;
const MOST_ROOM: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Step {
    Layer(u32),
    Masked(usize),
}

pub(super) struct Masked {
    pub(super) area: [u32; 4],
    pub(super) shape: Vec<Step>,
    pub(super) content: Vec<Step>,
}

// Each one comes after those that are inside of it.
pub(super) struct Masks<'a, C> {
    layers: &'a [DrawnLayer<C>],
    viewport: Viewport,
    pub(super) all: Vec<Masked>,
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
                Some(base) => steps.extend(self.masked(run, base.index(), outer)),
            }
        }
        steps
    }

    fn masked(&mut self, layers: &[u32], base: usize, outer: Option<MaskPart>) -> Option<Step> {
        let clip = self.layers[base].place.clip;
        let [width, height] = [self.viewport.width, self.viewport.height];
        let area = clip.map_or(Some([0, 0, width, height]), |clip| {
            self.viewport.scissor(clip.rect)
        });
        let is_shape = |index: &u32| {
            let part = self.part_of(*index, outer);
            part.is_some_and(|part| part.is_shape)
        };
        let (shape, content): (Vec<u32>, Vec<u32>) = layers.iter().copied().partition(is_shape);
        let paints = |index: &u32| self.layers[*index as usize].paints();
        if ![&shape, &content]
            .into_iter()
            .all(|side| side.iter().any(paints))
        {
            return None;
        }
        let part = self.part_of(layers[0], outer)?;
        let mut side = |layers: &[u32], is_shape: bool| {
            self.steps_of(layers, Some(MaskPart { is_shape, ..part }))
        };
        let masked = Masked {
            area: area?,
            shape: side(&shape, true),
            content: side(&content, false),
        };
        self.all.push(masked);
        Some(Step::Masked(self.all.len() - 1))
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
        [_, _, width, height]: [u32; 4],
    ) -> Result<Canvas<T>, G::Error> {
        let used = memory.gpu.next_frame();
        let size = [width, height].map(|side| side.next_multiple_of(SIDE_STEP));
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
