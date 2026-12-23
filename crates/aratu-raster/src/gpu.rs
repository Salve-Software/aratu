//! The processor as the renderer's GPU: its buffers and textures are in memory, and a frame is done
//! as soon as it is drawn.

use std::cell::RefCell;
use std::convert::Infallible;
use std::marker::PhantomData;
use std::ops::Range;
use std::rc::Rc;

use aratu_render::{Gpu, LayerConstants, Pass, Shader, TexelFormat};
use aratu_scene::{AtlasRegion, GlyphStyle, ImageStyle, QuadStyle, Rect, Rgba};

use crate::blend::{pack, premultiplied};
use crate::boxes::{self, Look};
use crate::canvas::{Area, Canvas, Surface};
use crate::mapping::Mapping;
use crate::shadows::ShadowMasks;
use crate::textures::{self, Texels};

type Slot = [u32; 4];

/// Draws with the processor into surfaces of one kind.
pub struct Raster<S> {
    frames: u64,
    masks: ShadowMasks,
    surfaces: PhantomData<fn(S)>,
}

impl<S> Default for Raster<S> {
    fn default() -> Self {
        Self {
            frames: 0,
            masks: ShadowMasks::default(),
            surfaces: PhantomData,
        }
    }
}

#[derive(Clone)]
pub struct Columns(Rc<RefCell<Vec<Slot>>>);

#[derive(Clone)]
pub struct Texture(Rc<RefCell<Texels>>);

impl<S: Surface> Gpu for Raster<S> {
    type Error = Infallible;
    type Columns = Columns;
    type Texture = Texture;
    type Target = RefCell<S>;
    type Pass<'a>
        = Painter<'a>
    where
        Self: 'a;

    fn next_frame(&self) -> u64 {
        self.frames + 1
    }

    fn is_in_flight(&self, _: u64) -> bool {
        false
    }

    fn columns(&mut self, bytes: u64) -> Result<Columns, Infallible> {
        let slots = vec![[0; 4]; bytes as usize / size_of::<Slot>()];
        Ok(Columns(Rc::new(RefCell::new(slots))))
    }

    fn write(&mut self, Columns(columns): &Columns, at: u64, bytes: &[u8]) {
        let mut slots = columns.borrow_mut();
        let memory: &mut [u8] = bytemuck::cast_slice_mut(&mut slots);
        memory[at as usize..][..bytes.len()].copy_from_slice(bytes);
    }

    fn stage_write(&mut self, columns: &Columns, at: u64, bytes: &[u8]) -> Result<(), Infallible> {
        self.write(columns, at, bytes);
        Ok(())
    }

    fn texture(&mut self, size: [u32; 2], texels: TexelFormat) -> Result<Texture, Infallible> {
        Ok(Texture(Rc::new(RefCell::new(Texels::new(size, texels)))))
    }

    fn upload_texels(
        &mut self,
        Texture(texels): &mut Texture,
        region: AtlasRegion,
        rows: &[u8],
    ) -> Result<(), Infallible> {
        texels.borrow_mut().write(region, rows);
        Ok(())
    }

    fn render_pass(
        &mut self,
        target: &RefCell<S>,
        clear: Rgba,
        draw: impl FnOnce(&mut Painter<'_>),
    ) -> Result<(), Infallible> {
        self.frames += 1;
        let surface = &mut *target.borrow_mut();
        let size = surface.size();
        let whole = Area::of([0, 0, size.0, size.1]);
        let mut canvas = Canvas::new(surface);
        let clear = pack(premultiplied(clear, 1.0));
        for y in whole.down.clone() {
            canvas.row(y, &whole.across).fill(clear);
        }
        draw(&mut Painter {
            canvas,
            size,
            clip: whole,
            mapping: None,
            shader: Shader::Whole,
            columns: None,
            texture: None,
            masks: &mut self.masks,
        });
        Ok(())
    }
}

pub struct Painter<'a> {
    canvas: Canvas<'a>,
    size: (u32, u32),
    clip: Area,
    mapping: Option<Mapping>,
    shader: Shader,
    columns: Option<Columns>,
    texture: Option<Texture>,
    masks: &'a mut ShadowMasks,
}

impl<S: Surface> Pass<Raster<S>> for Painter<'_> {
    fn clip(&mut self, area: [u32; 4]) {
        self.clip = Area::of(area);
    }

    fn layer(&mut self, layer: &LayerConstants) {
        self.mapping = Some(Mapping::new(layer, self.size));
    }

    fn shader(&mut self, shader: Shader) {
        self.shader = shader;
    }

    fn columns(&mut self, columns: &Columns) {
        self.columns = Some(columns.clone());
    }

    fn texture(&mut self, texture: &Texture) {
        self.texture = Some(texture.clone());
    }

    fn draw(&mut self, vertex: i32, corners: u32, ahead: u32) {
        let quads = match self.shader {
            Shader::RichCut | Shader::WholeCut => 4,
            _ => 1,
        };
        let (first, count) = (
            vertex as usize / (4 * quads),
            corners as usize / (6 * quads),
        );
        self.draw_slots(first..first + count, ahead as usize);
    }
}

impl Painter<'_> {
    fn draw_slots(&mut self, drawn: Range<usize>, ahead: usize) {
        let (Some(mapping), Some(Columns(columns))) = (self.mapping, &self.columns) else {
            return;
        };
        let slots = columns.borrow();
        let (rects, styles) = slots.split_at(slots.len() / 2);
        let rects: &[Rect] = bytemuck::cast_slice(rects);
        let boxes: &[QuadStyle] = bytemuck::cast_slice(styles);
        let texture = self.texture.as_ref().map(|Texture(texels)| texels.borrow());
        let (canvas, clip) = (&mut self.canvas, &self.clip);
        let is_free = |slot: &usize| rects[*slot].w <= 0.0 && rects[*slot].h <= 0.0;
        let used = drawn.filter(|slot| !is_free(slot));
        match self.shader {
            Shader::Glyph => {
                let glyphs: &[GlyphStyle] = bytemuck::cast_slice(styles);
                let Some(atlas) = &texture else { return };
                for slot in used {
                    textures::paint_glyph(canvas, clip, mapping, rects[slot], &glyphs[slot], atlas);
                }
            }
            Shader::Picture => {
                let pictures: &[ImageStyle] = bytemuck::cast_slice(styles);
                let Some(image) = &texture else { return };
                for slot in used {
                    let (rect, style) = (rects[slot], &pictures[slot]);
                    textures::paint_picture(canvas, clip, mapping, rect, style, image);
                }
            }
            Shader::Hole => {
                for slot in used {
                    boxes::erase(canvas, clip, mapping, rects[slot], &boxes[slot]);
                }
            }
            _ => {
                for slot in used {
                    let hidden = if ahead > 0 {
                        boxes::pixels_hidden_by(rects[slot + ahead], &boxes[slot + ahead], mapping)
                    } else {
                        Area::EMPTY
                    };
                    if let Some(look) = Look::new(rects[slot], &boxes[slot], mapping) {
                        look.paint(canvas, clip, mapping, hidden, self.masks);
                    }
                }
            }
        }
    }
}
