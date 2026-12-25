//! The draw calls of a pass, which sets only what is other than for the one before.

use std::ops::Range;

use aratu_scene::NativeViewFrame;

use super::{DrawnLayer, StoreSpan, Textures};
use crate::{Gpu, LayerConstants, Pass, Shader, Viewport, draw_calls};

pub(super) struct LayerPainter<'a, G: Gpu, P> {
    pass: &'a mut P,
    viewport: Viewport,
    clip: [u32; 4],
    in_corners: bool,
    shader: Option<Shader>,
    columns: *const G::Columns,
    texture: *const G::Texture,
    pub(super) draw_calls: u32,
}

impl<'a, G: Gpu, P: Pass<G>> LayerPainter<'a, G, P> {
    pub(super) fn new(pass: &'a mut P, viewport: Viewport) -> Self {
        Self {
            pass,
            viewport,
            clip: [0, 0, viewport.width, viewport.height],
            in_corners: false,
            shader: None,
            columns: std::ptr::null(),
            texture: std::ptr::null(),
            draw_calls: 0,
        }
    }

    pub(super) fn draw_layer(
        &mut self,
        layer: &mut DrawnLayer<G::Columns>,
        textures: &mut Textures<G::Texture>,
        from: u32,
        now: u64,
    ) {
        let whole = [0, 0, self.viewport.width, self.viewport.height];
        let is_empty = layer.quads.is_none() && layer.pictures.is_none() && layer.glyphs.is_none();
        if is_empty || layer.place.opacity <= 0.0 {
            return;
        }
        let clip = layer.place.clip;
        let Some(clip) = clip.map_or(Some(whole), |clip| self.viewport.scissor(clip.rect)) else {
            return;
        };
        if clip != self.clip {
            self.clip = clip;
            self.pass.clip(clip);
        }
        self.in_corners = layer.place.has_round_clip();
        (self.pass).layer(&LayerConstants::new(&layer.place, self.viewport));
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

    pub(super) fn cut_hole(&mut self, layer: &DrawnLayer<G::Columns>, holes: &[u32]) {
        let view = layer
            .native_view
            .filter(|view| holes.contains(&view.number));
        let (Some(NativeViewFrame { slot, .. }), Some(quads)) = (view, &layer.quads) else {
            return;
        };
        let clip = layer.place.clip;
        let is_seen = clip.is_none_or(|clip| self.viewport.scissor(clip.rect).is_some());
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
