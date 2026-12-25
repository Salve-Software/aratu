//! A GPU in memory, which completes its frames as late as allowed.

use std::cell::RefCell;
use std::collections::VecDeque;
use std::ops::Range;
use std::rc::Rc;

use aratu_render::{Arcs, Gpu, LayerConstants, Pass, Shader, TexelFormat};
use aratu_scene::{GlyphStyle, ImageStyle, QuadKind, QuadStyle, Rect, Rgba, TexelRegion};

use crate::VIEWPORT;

const SLOT: u64 = 16;
pub(crate) const LATE: usize = 3;

pub(crate) type Memory = Rc<RefCell<Vec<u8>>>;

#[derive(Clone)]
pub(crate) struct Sheet {
    width: usize,
    each: usize,
    texels: Memory,
}

impl Sheet {
    fn rows(&self, [x, y, width, height]: [usize; 4]) -> Vec<u8> {
        let texels = self.texels.borrow();
        let rows = (y..y + height).map(|row| (row * self.width + x) * self.each);
        rows.flat_map(|at| texels[at..at + width * self.each].to_vec())
            .collect()
    }
}

#[derive(Debug, PartialEq)]
pub(crate) enum Thing {
    Layer(LayerConstants, [u32; 4]),
    Box(Rect, QuadStyle),
    Ramp(Rect, QuadStyle, Vec<u8>),
    Picture(Rect, ImageStyle, Vec<u8>),
    Glyph(Rect, GlyphStyle, Vec<u8>),
}

pub(crate) struct Draw {
    layer: LayerConstants,
    clip: [u32; 4],
    shader: Shader,
    columns: Memory,
    sheet: Option<Sheet>,
    slots: Range<u64>,
}

impl Draw {
    fn reads(&self) -> [Range<u64>; 2] {
        let half = self.columns.borrow().len() as u64 / 2;
        [0, half].map(|first| first + self.slots.start * SLOT..first + self.slots.end * SLOT)
    }

    fn run(&self, shown: &mut Vec<Thing>) {
        if let Some(layer) = changed_layer(shown, Thing::Layer(self.layer, self.clip)) {
            shown.push(layer);
        }
        let columns = self.columns.borrow();
        let half = columns.len() as u64 / 2;
        for slot in self.slots.clone() {
            let cell = |first: u64| {
                let at = (first + slot * SLOT) as usize;
                &columns[at..at + SLOT as usize]
            };
            let rect: Rect = bytemuck::pod_read_unaligned(cell(0));
            if rect.w <= 0.0 || rect.h <= 0.0 {
                continue;
            }
            let rows = |region: [usize; 4]| self.sheet.as_ref().expect("a texture").rows(region);
            shown.push(match self.shader {
                Shader::Picture | Shader::PictureInCorners => {
                    let style: QuadStyle = bytemuck::pod_read_unaligned(cell(half));
                    if let QuadKind::Ramp { number } = style.kind() {
                        let row = rows([0, number.into(), 1024, 1]);
                        Thing::Ramp(rect, style, row)
                    } else {
                        let style: ImageStyle = bytemuck::pod_read_unaligned(cell(half));
                        Thing::Picture(rect, style, rows([0, 0, 2, 2]))
                    }
                }
                Shader::Glyph | Shader::GlyphInCorners => {
                    let style: GlyphStyle = bytemuck::pod_read_unaligned(cell(half));
                    Thing::Glyph(rect, style, rows(style.atlas.map(usize::from)))
                }
                _ => {
                    let style = bytemuck::pod_read_unaligned(cell(half));
                    Thing::Box(rect, style)
                }
            });
        }
    }
}

pub(crate) struct Write {
    columns: Memory,
    at: u64,
    bytes: Vec<u8>,
}

impl Sheet {
    fn writes(&self, region: TexelRegion, rows: &[u8]) -> impl Iterator<Item = Write> {
        let row = region.width as usize * self.each;
        assert_eq!(rows.len(), row * region.height as usize);
        let rows = (region.y as usize..).zip(rows.chunks_exact(row));
        rows.map(move |(y, texels)| Write {
            columns: Rc::clone(&self.texels),
            at: ((y * self.width + region.x as usize) * self.each) as u64,
            bytes: texels.to_vec(),
        })
    }
}

impl Write {
    fn run(&self) {
        let at = self.at as usize;
        self.columns.borrow_mut()[at..at + self.bytes.len()].copy_from_slice(&self.bytes);
    }
}

#[derive(Default)]
pub(crate) struct Fake {
    given: u64,
    done: u64,
    waiting: Vec<Write>,
    pub(crate) frames: VecDeque<(Vec<Write>, Vec<Draw>)>,
    pub(crate) shown: Vec<Vec<Thing>>,
    pub(crate) made: usize,
    pub(crate) canvases: Vec<Memory>,
    pub(crate) apart: Vec<Vec<Shader>>,
}

impl Fake {
    pub(crate) fn run(&mut self) {
        let (writes, draws) = self.frames.pop_front().expect("a frame");
        writes.iter().for_each(Write::run);
        let mut shown = Vec::new();
        for draw in draws {
            draw.run(&mut shown);
        }
        self.shown.push(shown);
        self.done += 1;
    }
}

pub(crate) struct FakePass<'a> {
    layer: LayerConstants,
    clip: [u32; 4],
    shader: Option<Shader>,
    columns: Option<Memory>,
    sheet: Option<Sheet>,
    draws: &'a mut Vec<Draw>,
}

impl<'a> FakePass<'a> {
    fn new(draws: &'a mut Vec<Draw>) -> Self {
        Self {
            layer: bytemuck::Zeroable::zeroed(),
            clip: [0, 0, VIEWPORT.width, VIEWPORT.height],
            shader: None,
            columns: None,
            sheet: None,
            draws,
        }
    }
}

impl Gpu for Fake {
    type Error = ();
    type Columns = Memory;
    type Texture = Sheet;
    type Target = ();
    type Pass<'a> = FakePass<'a>;

    fn next_frame(&self) -> u64 {
        self.given + 1
    }

    fn is_in_flight(&self, frame: u64) -> bool {
        frame > self.done
    }

    fn columns(&mut self, bytes: u64) -> Result<Memory, ()> {
        self.made += 1;
        Ok(Rc::new(RefCell::new(vec![0; bytes as usize])))
    }

    fn write(&mut self, columns: &Memory, at: u64, bytes: &[u8]) {
        let ends = at..at + bytes.len() as u64;
        for draw in self.frames.iter().flat_map(|(_, draws)| draws) {
            let is_read = |read: Range<u64>| read.start < ends.end && ends.start < read.end;
            let same = Rc::ptr_eq(&draw.columns, columns);
            assert!(
                !same || !draw.reads().into_iter().any(is_read),
                "it is read"
            );
        }
        columns.borrow_mut()[at as usize..ends.end as usize].copy_from_slice(bytes);
    }

    fn stage_write(&mut self, columns: &Memory, at: u64, bytes: &[u8]) -> Result<(), ()> {
        self.waiting.push(Write {
            columns: Rc::clone(columns),
            at,
            bytes: bytes.to_vec(),
        });
        Ok(())
    }

    fn texture(&mut self, [width, height]: [u32; 2], texels: TexelFormat) -> Result<Sheet, ()> {
        let each = if texels == TexelFormat::Color { 4 } else { 1 };
        let width = width as usize;
        let texels = Rc::new(RefCell::new(vec![9; width * height as usize * each]));
        Ok(Sheet {
            width,
            each,
            texels,
        })
    }

    fn upload_texels(
        &mut self,
        sheet: &mut Sheet,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), ()> {
        for draw in self.frames.iter().flat_map(|(_, draws)| draws) {
            let sampled = draw
                .sheet
                .as_ref()
                .filter(|_| matches!(draw.shader, Shader::Picture | Shader::PictureInCorners));
            let is_same = |sampled: &Sheet| Rc::ptr_eq(&sampled.texels, &sheet.texels);
            assert!(!sampled.is_some_and(is_same), "it is sampled");
        }
        sheet.writes(region, rows).for_each(|write| write.run());
        Ok(())
    }

    fn stage_texels(
        &mut self,
        sheet: &mut Sheet,
        region: TexelRegion,
        rows: &[u8],
    ) -> Result<(), ()> {
        self.waiting.extend(sheet.writes(region, rows));
        Ok(())
    }

    fn canvas(&mut self, size: [u32; 2]) -> Result<Sheet, ()> {
        let sheet = self.texture(size, TexelFormat::Color)?;
        self.canvases.push(Rc::clone(&sheet.texels));
        Ok(sheet)
    }

    fn draw_apart(
        &mut self,
        (): &(),
        canvas: &Sheet,
        draw: impl FnOnce(&mut FakePass<'_>),
    ) -> Result<(), ()> {
        let is_known = |known: &Memory| Rc::ptr_eq(known, &canvas.texels);
        assert!(self.canvases.iter().any(is_known));
        let mut draws = Vec::new();
        draw(&mut FakePass::new(&mut draws));
        let shaders = draws.iter().map(|draw| draw.shader);
        self.apart.push(shaders.collect());
        Ok(())
    }

    fn render_pass(
        &mut self,
        (): &(),
        _: Rgba,
        draw: impl FnOnce(&mut FakePass<'_>),
    ) -> Result<(), ()> {
        let mut draws = Vec::new();
        draw(&mut FakePass::new(&mut draws));
        self.frames
            .push_back((std::mem::take(&mut self.waiting), draws));
        self.given += 1;
        Ok(())
    }
}

impl Pass<Fake> for FakePass<'_> {
    fn clip(&mut self, area: [u32; 4]) {
        assert_ne!(area, self.clip, "set only when it changes");
        self.clip = area;
    }

    fn layer(&mut self, layer: &LayerConstants) {
        self.layer = *layer;
    }

    fn shader(&mut self, shader: Shader) {
        assert_ne!(self.shader, Some(shader), "set only when it changes");
        self.shader = Some(shader);
    }

    fn columns(&mut self, columns: &Memory) {
        self.columns = Some(Rc::clone(columns));
    }

    fn texture(&mut self, sheet: &Sheet) {
        self.sheet = Some(sheet.clone());
    }

    fn draw(&mut self, vertex: i32, corners: u32, ahead: u32) {
        let shader = self.shader.expect("a shader");
        let is_cut = matches!(shader, Shader::RichCut | Shader::WholeCut);
        assert_eq!(is_cut, ahead > 0);
        let in_corners = shader as usize >= Shader::BoxInCorners as usize;
        let in_corners = in_corners && shader.uses_columns();
        assert_eq!(in_corners, self.layer.arcs != Arcs::NONE);
        let quads = if is_cut { 4 } else { 1 };
        let first = vertex as u64 / 4 / quads;
        self.draws.push(Draw {
            layer: self.layer,
            clip: self.clip,
            shader,
            columns: self.columns.clone().unwrap_or_default(),
            sheet: self.sheet.clone(),
            slots: first..first + u64::from(corners) / 6 / quads,
        });
    }
}

pub(crate) fn changed_layer(shown: &[Thing], layer: Thing) -> Option<Thing> {
    let mut layers = shown.iter().rev();
    let last = layers.find(|thing| matches!(thing, Thing::Layer(..)));
    (last != Some(&layer)).then_some(layer)
}
