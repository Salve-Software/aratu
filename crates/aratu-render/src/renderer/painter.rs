//! The draw calls of a pass, which sets only what is other than for the one before.

use std::ops::Range;

use aratu_scene::{NativeViewFrame, Placement};

use super::masks::{Area, Canvas, CanvasPart, Step, within};
use super::{DrawnLayer, StoreSpan, Textures};
use crate::gpu::Sight;
use crate::{BoxShader, Gpu, LayerConstants, Pass, Shader, Viewport, draw_calls};

pub(super) struct Drawn<'a, G: Gpu> {
    pub(super) layers: &'a mut [DrawnLayer<G::Columns>],
    pub(super) textures: &'a mut Textures<G::Texture>,
    pub(super) holes: &'a [u32],
    pub(super) masked: Vec<(Vec<CanvasPart>, Canvas<G::Texture>)>,
    pub(super) frame: u64,
    pub(super) draw_calls: u32,
}

pub(super) struct LayerPainter<'a, G: Gpu, P> {
    pass: &'a mut P,
    viewport: Viewport,
    sight: Sight,
    crop: Area,
    clip: Area,
    in_corners: bool,
    shader: Option<Shader>,
    columns: *const G::Columns,
    texture: *const G::Texture,
    pub(super) draw_calls: u32,
}

impl<'a, G: Gpu, P: Pass<G>> LayerPainter<'a, G, P> {
    pub(super) fn new(pass: &'a mut P, viewport: Viewport, sight: Sight) -> Self {
        let [width, height] = sight.size;
        Self {
            pass,
            viewport,
            crop: sight.area,
            sight,
            clip: [0, 0, width, height],
            in_corners: false,
            shader: None,
            columns: std::ptr::null(),
            texture: std::ptr::null(),
            draw_calls: 0,
        }
    }

    pub(super) fn look_at(&mut self, sight: Sight) {
        (self.crop, self.sight) = (sight.area, sight);
    }

    pub(super) fn draw_layers(
        &mut self,
        layers: &[u32],
        drawn: &mut Drawn<'_, G>,
        first_slot: u32,
    ) {
        let mut from = first_slot;
        for index in layers {
            self.draw_step(*index, drawn, std::mem::take(&mut from));
        }
    }

    pub(super) fn draw(&mut self, steps: &[Step], drawn: &mut Drawn<'_, G>, first_slot: u32) {
        let mut from = first_slot;
        for step in steps {
            match step {
                Step::Layer(index) => self.draw_step(*index, drawn, std::mem::take(&mut from)),
                Step::Within(area, inside) => {
                    let before = self.crop;
                    if let Some(crop) = within(*area, before) {
                        self.crop = crop;
                        self.draw(inside, drawn, 0);
                        self.crop = before;
                    }
                }
                Step::Masked(at) => {
                    let (parts, canvas) = &drawn.masked[*at];
                    for part in parts {
                        self.draw_canvas(&canvas.texture, part, Shader::Canvas);
                    }
                }
            }
        }
    }

    fn draw_step(&mut self, index: u32, drawn: &mut Drawn<'_, G>, from: u32) {
        let layer = &mut drawn.layers[index as usize];
        self.draw_layer(layer, drawn.textures, from, drawn.frame);
        self.cut_hole(layer, drawn.holes);
    }

    fn clip_to(&mut self, clip: Area) {
        let ([x, y, ..], [left, top]) = (self.sight.area, self.sight.at);
        let clip = [clip[0] - x + left, clip[1] - y + top, clip[2], clip[3]];
        if clip != self.clip {
            self.clip = clip;
            self.pass.clip(clip);
        }
    }

    // The picture starts where the first pixel of the canvas would go, and only a part of it shows.
    pub(super) fn draw_canvas(&mut self, canvas: &G::Texture, part: &CanvasPart, shader: Shader) {
        let CanvasPart { area, at } = part;
        let Some(clip) = within(*area, self.crop) else {
            return;
        };
        self.clip_to(clip);
        let scale = self.viewport.scale;
        let place = Placement {
            offset: [0, 1].map(|axis| (area[axis] as f32 - at[axis] as f32) / scale),
            stretch: [0, 1].map(|axis| (at[axis] + area[axis + 2]) as f32 / scale),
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
        let whole = self.crop;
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
                if shader != BoxShader::Ramp {
                    return self.draw_slots(quads, slots, ahead);
                }
                for (image, slots) in layer.plan.sampled(slots) {
                    let texture = match image {
                        Some(image) => textures.image(image),
                        None => textures.ramps(),
                    };
                    if let Some(held) = texture {
                        held.used = now;
                        self.sample(&held.texture);
                        self.draw_slots(quads, slots, 0);
                    }
                }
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
            clip.is_some_and(|clip| within(clip, self.crop).is_some())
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
