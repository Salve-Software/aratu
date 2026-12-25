//! The draw calls of a pass, which sets only what is other than for the one before.

use std::ops::Range;

use aratu_scene::{NativeViewFrame, Placement};

use super::masks::{Canvas, Step};
use super::{DrawnLayer, StoreSpan, Textures};
use crate::gpu::Sight;
use crate::{Gpu, LayerConstants, Pass, Shader, Viewport, draw_calls};

pub(super) struct Drawn<'a, G: Gpu> {
    pub(super) layers: &'a mut [DrawnLayer<G::Columns>],
    pub(super) textures: &'a mut Textures<G::Texture>,
    pub(super) holes: &'a [u32],
    pub(super) masked: Vec<([u32; 4], Canvas<G::Texture>)>,
    pub(super) frame: u64,
    pub(super) draw_calls: u32,
}

pub(super) struct LayerPainter<'a, G: Gpu, P> {
    pass: &'a mut P,
    viewport: Viewport,
    sight: Sight,
    clip: [u32; 4],
    in_corners: bool,
    shader: Option<Shader>,
    columns: *const G::Columns,
    texture: *const G::Texture,
    pub(super) draw_calls: u32,
}

fn within([x, y, width, height]: [u32; 4], other: [u32; 4]) -> Option<[u32; 4]> {
    let [left, top] = [x.max(other[0]), y.max(other[1])];
    let right = (x + width).min(other[0] + other[2]);
    let bottom = (y + height).min(other[1] + other[3]);
    (right > left && bottom > top).then(|| [left, top, right - left, bottom - top])
}

impl<'a, G: Gpu, P: Pass<G>> LayerPainter<'a, G, P> {
    pub(super) fn new(pass: &'a mut P, viewport: Viewport, sight: Sight) -> Self {
        let [width, height] = sight.size;
        Self {
            pass,
            viewport,
            sight,
            clip: [0, 0, width, height],
            in_corners: false,
            shader: None,
            columns: std::ptr::null(),
            texture: std::ptr::null(),
            draw_calls: 0,
        }
    }

    pub(super) fn draw(
        &mut self,
        steps: impl IntoIterator<Item = Step>,
        drawn: &mut Drawn<'_, G>,
        first_slot: u32,
    ) {
        let mut from = first_slot;
        for step in steps {
            match step {
                Step::Layer(index) => {
                    let layer = &mut drawn.layers[index as usize];
                    let from = std::mem::take(&mut from);
                    self.draw_layer(layer, drawn.textures, from, drawn.frame);
                    self.cut_hole(layer, drawn.holes);
                }
                Step::Masked(at) => {
                    let (area, canvas) = &drawn.masked[at];
                    self.draw_canvas(&canvas.texture, *area, Shader::Canvas);
                }
            }
        }
    }

    fn clip_to(&mut self, clip: [u32; 4]) {
        let [x, y, ..] = self.sight.area;
        let clip = [clip[0] - x, clip[1] - y, clip[2], clip[3]];
        if clip != self.clip {
            self.clip = clip;
            self.pass.clip(clip);
        }
    }

    pub(super) fn draw_canvas(&mut self, canvas: &G::Texture, area: [u32; 4], shader: Shader) {
        let Some(clip) = within(area, self.sight.area) else {
            return;
        };
        self.clip_to(clip);
        let [x, y, width, height] = area.map(|side| side as f32 / self.viewport.scale);
        let place = Placement {
            offset: [x, y],
            stretch: [width, height],
            ..Placement::default()
        };
        (self.pass).layer(&LayerConstants::new(
            &place,
            self.viewport.scale,
            &self.sight,
        ));
        self.in_corners = false;
        self.bind(shader);
        self.sample(canvas);
        self.pass.draw(0, 6, 0);
        self.draw_calls += 1;
    }

    fn draw_layer(
        &mut self,
        layer: &mut DrawnLayer<G::Columns>,
        textures: &mut Textures<G::Texture>,
        from: u32,
        now: u64,
    ) {
        if !layer.paints() {
            return;
        }
        let whole = self.sight.area;
        let clip = layer.place.clip.map_or(Some(whole), |clip| {
            within(self.viewport.scissor(clip.rect)?, whole)
        });
        let Some(clip) = clip else {
            return;
        };
        self.clip_to(clip);
        self.in_corners = layer.place.has_round_clip();
        let constants = LayerConstants::new(&layer.place, self.viewport.scale, &self.sight);
        self.pass.layer(&constants);
        if let Some(quads) = &mut layer.quads {
            quads.used = now;
            let sight = self.viewport.visible_rect(clip, &layer.place);
            (layer.plan).runs(from, sight, &layer.place, |shader, ahead, slots| {
                self.bind(Shader::for_box(shader, ahead));
                self.draw_slots(quads, slots, ahead);
            });
        }
        if let Some(pictures) = &mut layer.pictures {
            for run in &layer.runs {
                let Some(image) = textures.image(run.image) else {
                    continue;
                };
                (image.used, pictures.used) = (now, now);
                self.bind(Shader::Picture);
                self.sample(&image.texture);
                let first = run.first as u32;
                self.draw_slots(pictures, first..first + run.count as u32, 0);
            }
        }
        if let (Some(glyphs), Some(atlas)) = (&mut layer.glyphs, &mut textures.atlas) {
            (atlas.used, glyphs.used) = (now, now);
            self.bind(Shader::Glyph);
            self.sample(&atlas.texture);
            self.draw_slots(glyphs, 0..glyphs.slots, 0);
        }
    }

    fn cut_hole(&mut self, layer: &DrawnLayer<G::Columns>, holes: &[u32]) {
        let view = layer
            .native_view
            .filter(|view| holes.contains(&view.number));
        let (Some(NativeViewFrame { slot, .. }), Some(quads)) = (view, &layer.quads) else {
            return;
        };
        let clip = layer.place.clip;
        let is_seen = clip.is_none_or(|clip| {
            let clip = self.viewport.scissor(clip.rect);
            clip.is_some_and(|clip| within(clip, self.sight.area).is_some())
        });
        if is_seen && layer.place.opacity > 0.0 {
            self.in_corners = layer.place.has_round_clip();
            self.bind(Shader::Hole);
            self.draw_slots(quads, slot..slot + 1, 0);
        }
    }

    fn bind(&mut self, shader: Shader) {
        let shader = if self.in_corners {
            shader.in_corners()
        } else {
            shader
        };
        if self.shader != Some(shader) {
            self.shader = Some(shader);
            self.pass.shader(shader);
        }
    }

    fn sample(&mut self, texture: &G::Texture) {
        if !std::ptr::eq(self.texture, texture) {
            self.texture = texture;
            self.pass.texture(texture);
        }
    }

    fn draw_slots(&mut self, span: &StoreSpan<G::Columns>, slots: Range<u32>, ahead: u32) {
        let columns: &G::Columns = &span.part;
        if !std::ptr::eq(self.columns, columns) {
            self.columns = columns;
            self.pass.columns(columns);
        }
        let first = span.part.start() as u32;
        let quads = if ahead > 0 { 4 } else { 1 };
        for (vertex, corners) in draw_calls(first + slots.start..first + slots.end, quads) {
            self.pass.draw(vertex, corners, ahead);
            self.draw_calls += 1;
        }
    }
}
