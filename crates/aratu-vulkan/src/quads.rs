use std::time::Instant;

use aratu_render::{Looks, SLOTS_A_DRAW, Start, SyncStats, Viewport, triangles};
use aratu_scene::{PictureRun, Placement, Rgba, Scene, Track, Transform};
use ash::vk;
use bytemuck::{Pod, Zeroable};

use crate::columns::{ColumnHeap, Span};
use crate::frames::{self, Frames};
use crate::gpu::{Error, Gpu};
use crate::memory::Buffer;
use crate::pipelines::Pipelines;
use crate::surface::Frame;
use crate::textures::Textures;
use crate::turn::Turn;

/// What the shaders take of a layer: the map from its points to the frame, and how much it shows.
#[repr(C)]
#[derive(Clone, Copy, Pod, Zeroable)]
pub(crate) struct LayerConstants {
    across: [f32; 2],
    down: [f32; 2],
    offset: [f32; 2],
    translate: [f32; 2],
    pixel: f32,
    opacity: f32,
}

impl LayerConstants {
    fn new(place: &Placement, viewport: Viewport, turn: Turn) -> Self {
        let clip = |side: u32| 2.0 * viewport.scale / side as f32;
        let (width, height) = (clip(viewport.width), clip(viewport.height));
        let Transform {
            matrix: [a, b, c, d],
            translate: [x, y],
        } = place.transform;
        let scale = viewport.scale * place.transform.scale();
        Self {
            across: turn.vector([a * width, b * height]),
            down: turn.vector([c * width, d * height]),
            offset: place.offset,
            translate: turn.vector([x * width - 1.0, y * height - 1.0]),
            pixel: 1.0 / scale.max(f32::MIN_POSITIVE),
            opacity: place.opacity,
        }
    }
}

#[derive(Default)]
struct GpuLayer {
    quads: Option<Span>,
    looks: Looks,
    pictures: Option<Span>,
    runs: Vec<PictureRun>,
    glyphs: Option<Span>,
    place: Placement,
    track: Option<Track>,
}

/// Draws a scene from the columns, with a texture per image the pictures show.
pub struct QuadRenderer {
    frames: Frames,
    layers: Vec<GpuLayer>,
    order: Vec<usize>,
    triangles: Buffer,
    columns: ColumnHeap,
    textures: Textures,
    pipelines: Pipelines,
    viewport: Option<Viewport>,
    gpu: Gpu,
}

impl QuadRenderer {
    /// The format of nearly every window, for pipelines made before there is one.
    pub(crate) const LIKELY: vk::Format = vk::Format::R8G8B8A8_UNORM;

    /// Makes the pipelines, ahead of any window; it is slow, and any thread may do it.
    pub fn new(gpu: &Gpu) -> Result<Self, Error> {
        let pipelines = Pipelines::new(&gpu.0, Self::LIKELY)?;
        let indices: Vec<u16> = triangles().collect();
        let (bytes, usage) = (
            bytemuck::cast_slice(&indices),
            vk::BufferUsageFlags::INDEX_BUFFER,
        );
        let triangles = Buffer::new(&gpu.0, bytes.len() as u64, usage, false)?;
        triangles.write(0, bytes);
        Ok(Self {
            frames: Frames::new(&gpu.0)?,
            layers: Vec::new(),
            order: Vec::new(),
            triangles,
            columns: ColumnHeap::new(&gpu.0, pipelines.columns),
            textures: Textures::new(&gpu.0, pipelines.image),
            pipelines,
            viewport: None,
            gpu: gpu.clone(),
        })
    }

    pub(crate) fn gpu(&self) -> &Gpu {
        &self.gpu
    }

    /// Lets go of what the GPU holds for the scene; the next `sync` brings all of it back.
    pub fn release(&mut self) {
        self.frames.finish();
        self.layers.clear();
        self.textures.release();
        self.columns.release();
    }

    /// Bytes of the GPU's memory held for the scene's slots, images and glyphs.
    pub fn held_bytes(&self) -> u64 {
        self.columns.bytes() + self.textures.bytes()
    }

    /// Makes the pipelines again if the ones there are do not draw in images of `format`.
    pub(crate) fn draw_in(&mut self, format: vk::Format) -> Result<(), Error> {
        self.frames.finish();
        self.pipelines.draw_in(format)
    }

    /// Writes only the pages that changed where the GPU reads them, and leaves the scene clean.
    pub fn sync(&mut self, scene: &mut Scene, viewport: Viewport) -> Result<SyncStats, Error> {
        let now = Instant::now();
        let mut stats = SyncStats::default();
        self.viewport = Some(viewport);
        self.frames.follow()?;

        scene.take_reorder();
        self.order.clear();
        self.order.extend(scene.order().iter().map(|id| id.index()));
        let frames = &mut self.frames;
        let mut pictures_changed = self.textures.is_behind(&scene.images);
        for (index, layer) in scene.layers_mut().iter_mut().enumerate() {
            if index == self.layers.len() {
                self.layers.push(GpuLayer::default());
                layer.invalidate();
            }
            let target = &mut self.layers[index];
            let columns = &mut self.columns;
            target.looks.sync(&layer.quads, viewport);
            columns.sync(&mut target.quads, &mut layer.quads, frames, &mut stats)?;
            if layer.pictures.is_dirty() {
                layer.pictures.runs(&mut target.runs);
                pictures_changed = true;
            }
            let pictures = &mut layer.pictures;
            columns.sync(&mut target.pictures, pictures, frames, &mut stats)?;
            columns.sync(&mut target.glyphs, &mut layer.glyphs, frames, &mut stats)?;
            if layer.take_track_change() {
                target.track = layer.track().cloned();
            }
            layer.advance(now);
            layer.take_clip_change();
            layer.take_offset_change();
            target.place = layer.placement();
        }
        self.columns.trim();

        if pictures_changed {
            let shown = self.layers.iter().flat_map(|layer| &layer.runs);
            let shown = shown.map(|run| run.image);
            (self.textures).sync_images(&scene.images, shown, frames, &mut stats)?;
        }
        (self.textures).sync_atlas(&mut scene.atlas, frames, &mut stats)?;
        self.textures.trim();
        Ok(stats)
    }

    /// The drawing area of the last `sync`.
    pub fn viewport(&self) -> Option<Viewport> {
        self.viewport
    }

    /// Whether some layer was still on its way along a track in the last frame drawn.
    pub fn is_playing(&self) -> bool {
        self.layers.iter().any(|layer| layer.track.is_some())
    }

    /// What `render` would wait for before it starts, to wait for without holding the renderer.
    pub fn backlog(&self) -> Backlog {
        Backlog {
            gpu: self.gpu.clone(),
            fence: self.frames.in_the_way(),
        }
    }

    /// The last frame drawn, to wait until the GPU is done with it.
    pub fn last_frame(&self) -> Backlog {
        Backlog {
            gpu: self.gpu.clone(),
            fence: self.frames.last(),
        }
    }

    /// Takes the layers that follow tracks to where they are at an instant.
    fn advance(&mut self, now: Instant) {
        for layer in &mut self.layers {
            let Some(track) = &layer.track else { continue };
            layer.place = track.at(now);
            if now >= track.end() {
                layer.track = None;
            }
        }
    }

    /// Clears the frame and draws the scene from the last `sync`; returns how many draw calls.
    pub fn render(&mut self, frame: &Frame, clear: Rgba) -> Result<u32, Error> {
        self.advance(Instant::now());
        let commands = self.frames.begin()?;
        self.textures.record(commands, &mut self.frames);
        let start = self.viewport.map(|viewport| {
            let layers = self.order.iter().map(|index| &self.layers[*index]);
            Start::find(
                viewport,
                clear,
                layers.map(|layer| (&layer.looks, &layer.place)),
            )
        });

        let device = &self.gpu.0.handle;
        let [width, height] = frame.size;
        let area = vk::Rect2D {
            offset: vk::Offset2D::default(),
            extent: vk::Extent2D { width, height },
        };
        let clears = [clear_value(start.map_or(clear, |start| start.clear))];
        let info = vk::RenderPassBeginInfo::default()
            .render_pass(frame.pass)
            .framebuffer(frame.framebuffer)
            .render_area(area)
            .clear_values(&clears);
        let viewport = vk::Viewport {
            x: 0.0,
            y: 0.0,
            width: width as f32,
            height: height as f32,
            min_depth: 0.0,
            max_depth: 1.0,
        };
        // SAFETY: the buffer is recording, and the frame's image stays until it is presented.
        unsafe {
            device.cmd_begin_render_pass(commands, &info, vk::SubpassContents::INLINE);
            device.cmd_set_viewport(commands, 0, &[viewport]);
            device.cmd_set_scissor(commands, 0, &[area]);
            let (triangles, kind) = (self.triangles.handle, vk::IndexType::UINT16);
            device.cmd_bind_index_buffer(commands, triangles, 0, kind);
        }
        let draw_calls = start.map_or(0, |start| self.draw(commands, frame.turn, start));
        // SAFETY: the pass was begun above in the same buffer.
        unsafe { self.gpu.0.handle.cmd_end_render_pass(commands) };
        self.frames.submit(frame.ready, frame.drawn)?;
        Ok(draw_calls)
    }

    fn draw(&mut self, commands: vk::CommandBuffer, turn: Turn, start: Start) -> u32 {
        let Some(bounds) = self.viewport else {
            return 0;
        };
        let now = self.frames.next();
        let whole = [0, 0, bounds.width, bounds.height];
        let mut pen = Pen {
            device: &self.gpu.0.handle,
            commands,
            layout: self.pipelines.layout,
            pipeline: vk::Pipeline::null(),
            image: vk::DescriptorSet::null(),
            columns: vk::DescriptorSet::null(),
            draw_calls: 0,
        };
        let mut scissor = whole;
        for (at, &index) in self.order.iter().enumerate().skip(start.layer) {
            let layer = &mut self.layers[index];
            let Placement { opacity, clip, .. } = layer.place;
            let empty = layer.quads.is_none() && layer.pictures.is_none() && layer.glyphs.is_none();
            if empty || opacity <= 0.0 {
                continue;
            }
            let Some(wanted) = clip.map_or(Some(whole), |clip| bounds.scissor(clip)) else {
                continue;
            };
            if wanted != scissor {
                scissor = wanted;
                pen.clip(turn.rect(wanted, [bounds.width, bounds.height]));
            }
            pen.tell(&LayerConstants::new(&layer.place, bounds, turn));
            if let Some(quads) = &mut layer.quads {
                quads.used = now;
                let sight = bounds.sight(wanted, &layer.place);
                layer.looks.runs(start.slot(at), sight, |look, slots| {
                    pen.take(self.pipelines.boxes(look));
                    pen.draw(quads, slots.start, slots.len() as u32);
                });
            }
            if let Some(pictures) = &mut layer.pictures {
                for run in &layer.runs {
                    let Some(texture) = self.textures.image(run.image) else {
                        continue;
                    };
                    (texture.used, pictures.used) = (now, now);
                    pen.take(self.pipelines.picture);
                    pen.sample(texture.set());
                    pen.draw(pictures, run.first as u32, run.count as u32);
                }
            }
            if let (Some(glyphs), Some(atlas)) = (&mut layer.glyphs, self.textures.atlas()) {
                (atlas.used, glyphs.used) = (now, now);
                pen.take(self.pipelines.glyph);
                pen.sample(atlas.set());
                pen.draw(glyphs, 0, glyphs.slots);
            }
        }
        pen.draw_calls
    }

    /// Records commands of its own after the frames so far, and waits for all of them.
    pub(crate) fn finish_with(
        &mut self,
        record: impl FnOnce(&ash::Device, vk::CommandBuffer),
    ) -> Result<(), Error> {
        let commands = self.frames.begin()?;
        record(&self.gpu.0.handle, commands);
        self.frames.submit(None, None)?;
        self.frames.finish();
        Ok(())
    }

    /// Waits for the frames so far, and lets go of what only they were using.
    pub fn finish(&mut self) {
        self.frames.finish();
        self.columns.trim();
        self.textures.trim();
    }
}

/// A frame to wait for, if any.
pub struct Backlog {
    gpu: Gpu,
    fence: Option<vk::Fence>,
}

impl Backlog {
    pub fn wait(self) -> Result<(), Error> {
        match self.fence {
            Some(fence) => frames::wait(&self.gpu.0, fence),
            None => Ok(()),
        }
    }
}

/// Records draws, and only the state that changes between them.
struct Pen<'a> {
    device: &'a ash::Device,
    commands: vk::CommandBuffer,
    layout: vk::PipelineLayout,
    pipeline: vk::Pipeline,
    image: vk::DescriptorSet,
    columns: vk::DescriptorSet,
    draw_calls: u32,
}

impl Pen<'_> {
    fn clip(&self, [x, y, width, height]: [u32; 4]) {
        let scissor = vk::Rect2D {
            offset: vk::Offset2D {
                x: x as i32,
                y: y as i32,
            },
            extent: vk::Extent2D { width, height },
        };
        // SAFETY: the buffer is recording a pass, and the scissor is inside the frame.
        unsafe { (self.device).cmd_set_scissor(self.commands, 0, &[scissor]) };
    }

    fn tell(&self, layer: &LayerConstants) {
        let (stage, bytes) = (vk::ShaderStageFlags::VERTEX, bytemuck::bytes_of(layer));
        // SAFETY: the buffer is recording, and the layout has one range, of these constants.
        unsafe {
            (self.device).cmd_push_constants(self.commands, self.layout, stage, 0, bytes);
        }
    }

    fn take(&mut self, pipeline: vk::Pipeline) {
        if self.pipeline != pipeline {
            self.pipeline = pipeline;
            let graphics = vk::PipelineBindPoint::GRAPHICS;
            // SAFETY: the buffer is recording a pass that the pipeline was made for.
            unsafe { (self.device).cmd_bind_pipeline(self.commands, graphics, pipeline) };
        }
    }

    fn sample(&mut self, image: vk::DescriptorSet) {
        if self.image != image {
            self.image = image;
            self.bind(0, image);
        }
    }

    fn bind(&self, at: u32, set: vk::DescriptorSet) {
        let graphics = vk::PipelineBindPoint::GRAPHICS;
        // SAFETY: the set is of the kind the layout has there, and `Frames` keeps what it binds.
        unsafe {
            (self.device).cmd_bind_descriptor_sets(
                self.commands,
                graphics,
                self.layout,
                at,
                &[set],
                &[],
            );
        }
    }

    fn draw(&mut self, span: &Span, first: u32, count: u32) {
        if self.columns != span.set() {
            self.columns = span.set();
            self.bind(1, self.columns);
        }
        let first = span.first() + first;
        for start in (first..first + count).step_by(SLOTS_A_DRAW as usize) {
            let slots = (first + count - start).min(SLOTS_A_DRAW);
            let vertex = (4 * start) as i32;
            // SAFETY: the buffer is recording a pass with a pipeline and what it reads bound, and
            // both the slots and the indices are inside their buffers.
            unsafe { (self.device).cmd_draw_indexed(self.commands, 6 * slots, 1, 0, vertex, 0) };
            self.draw_calls += 1;
        }
    }
}

fn clear_value(color: Rgba) -> vk::ClearValue {
    let [r, g, b, a] = color.0.map(|channel| f32::from(channel) / 255.0);
    vk::ClearValue {
        color: vk::ClearColorValue {
            float32: [r * a, g * a, b * a, a],
        },
    }
}

#[cfg(test)]
mod tests {
    use aratu_scene::{Atlas, GlyphStyle, Image, ImageStyle, QuadStyle, Rect};

    use super::*;
    use crate::Offscreen;
    use crate::frames::Retired;

    const VIEWPORT: Viewport = Viewport {
        width: 48,
        height: 16,
        scale: 1.0,
    };
    const RED: Rgba = Rgba::rgb(255, 0, 0);
    const BLUE: Rgba = Rgba::rgb(0, 0, 255);
    const GREEN: Rgba = Rgba::rgb(0, 255, 0);

    fn open() -> Option<(Gpu, QuadRenderer)> {
        let gpu = match Gpu::new() {
            Ok(gpu) => gpu,
            Err(error) => {
                eprintln!("skipping GPU test: {error}");
                return None;
            }
        };
        let renderer = QuadRenderer::new(&gpu).expect("the pipelines");
        Some((gpu, renderer))
    }

    /// Bytes that go from one half of a buffer to the other, as many times as it takes to be slow.
    const LOAD: u64 = 16 << 20;

    /// Draws a frame that is still not done when this returns, by giving the GPU copies before it.
    fn draw_late(gpu: &Gpu, renderer: &mut QuadRenderer, target: &Offscreen) {
        let usage = vk::BufferUsageFlags::TRANSFER_SRC | vk::BufferUsageFlags::TRANSFER_DST;
        let load = Buffer::new(&gpu.0, 2 * LOAD, usage, false).expect("a buffer");
        let copy = [vk::BufferCopy::default().dst_offset(LOAD).size(LOAD)];
        let copied = [vk::MemoryBarrier::default()
            .src_access_mask(vk::AccessFlags::TRANSFER_WRITE)
            .dst_access_mask(vk::AccessFlags::TRANSFER_WRITE)];
        let all = vk::PipelineStageFlags::ALL_COMMANDS;
        let none = vk::DependencyFlags::empty();
        for times in (3..16).map(|power| 1 << power) {
            let commands = renderer.frames.begin().expect("a frame");
            for _ in 0..times {
                // SAFETY: the buffer is recording, and the load outlives the frames below.
                unsafe {
                    let device = &gpu.0.handle;
                    device.cmd_copy_buffer(commands, load.handle, load.handle, &copy);
                    device.cmd_pipeline_barrier(commands, all, all, none, &copied, &[], &[]);
                }
            }
            renderer.frames.submit(None, None).expect("a submission");
            let late = renderer.frames.next();
            target.draw(renderer, Rgba::WHITE).expect("a frame");
            renderer.frames.follow().expect("a device");
            if renderer.frames.uses(late) {
                renderer.frames.retire(late, Retired::Load(load));
                return;
            }
            renderer.finish();
        }
        panic!("the GPU was never late");
    }

    fn at(pixels: &[u8], x: usize, y: usize) -> Rgba {
        let start = (y * VIEWPORT.width as usize + x) * 4;
        Rgba([0, 1, 2, 3].map(|channel| pixels[start + channel]))
    }

    /// A quad, a picture and a glyph of eight by eight, side by side, each on a layer.
    fn scene() -> Scene {
        let mut scene = Scene::new();
        scene.atlas = Atlas::new(64, 64);
        let square = Rect::new(0.0, 0.0, 8.0, 8.0);
        let layer = scene.push_layer();
        scene[layer].quads.insert(square, QuadStyle::fill(RED));

        let image = Image::new(8, 8, RED.0.repeat(64)).expect("four bytes a texel");
        let image = scene.images.insert(image);
        let layer = scene.push_layer();
        let picture = ImageStyle::new(image.slot(), [0, 0, 8, 8]);
        scene[layer].pictures.insert(square.at(16.0, 0.0), picture);

        let [x, y, w, h] = scene.atlas.allocate(8, 8).expect("room");
        scene.atlas.write([x, y, w, h], &[255; 64]);
        let layer = scene.push_layer();
        let glyph = GlyphStyle::new(x, y, w, h, RED);
        scene[layer].glyphs.insert(square.at(32.0, 0.0), glyph);
        scene
    }

    /// The same places in another color, all by changes to what is there or was there before.
    fn repaint(scene: &mut Scene, round: usize) {
        let [quads, pictures, glyphs] = [0, 1, 2].map(|at| scene.order()[at]);
        let square = Rect::new(0.0, 0.0, 8.0, 8.0);
        let color = [BLUE, GREEN, RED][round % 3];

        for _ in 0..40 << round {
            scene[quads].quads.insert(square, QuadStyle::fill(color));
        }

        let gone = scene[pictures].pictures.styles()[0].image;
        let image = Image::new(8, 8, color.0.repeat(64)).expect("four bytes a texel");
        let fresh = scene.images.insert(image);
        let styles = scene[pictures].pictures.styles().len();
        let picture = ImageStyle::new(fresh.slot(), [0, 0, 8, 8]);
        assert_ne!(gone, fresh.slot(), "round {round}, {styles} pictures");
        let rect = square.at(16.0, 0.0);
        scene[pictures] = Default::default();
        scene[pictures].invalidate();
        scene[pictures].pictures.insert(rect, picture);

        let style = scene[glyphs].glyphs.styles()[0];
        scene[glyphs] = Default::default();
        scene[glyphs].invalidate();
        let glyph = GlyphStyle { color, ..style };
        scene[glyphs].glyphs.insert(square.at(32.0, 0.0), glyph);
        scene.atlas.invalidate();
    }

    #[test]
    fn what_the_gpu_let_go_of_comes_back_with_the_next_sync() {
        let Some((gpu, mut renderer)) = open() else {
            return;
        };
        let target = Offscreen::new(&gpu, 48, 16, Turn::None).expect("a target");
        let mut scene = scene();
        renderer.sync(&mut scene, VIEWPORT).expect("buffers");
        target.draw(&mut renderer, Rgba::WHITE).expect("a frame");
        let before = target.read(&mut renderer).expect("the pixels");
        let held = renderer.held_bytes();

        renderer.release();
        let released = renderer.held_bytes();
        renderer.sync(&mut scene, VIEWPORT).expect("buffers");
        target.draw(&mut renderer, Rgba::WHITE).expect("a frame");

        assert!(held > 0 && released == 0, "{held} bytes, then {released}");
        assert_eq!(target.read(&mut renderer).expect("the pixels"), before);
    }

    #[test]
    fn a_frame_on_the_gpu_keeps_the_scene_it_was_drawn_from() {
        let Some((gpu, mut renderer)) = open() else {
            return;
        };
        let target = Offscreen::new(&gpu, 48, 16, Turn::None).expect("a target");
        let mut scene = scene();
        renderer.sync(&mut scene, VIEWPORT).expect("buffers");
        let mut color = RED;
        for round in 0..4 {
            draw_late(&gpu, &mut renderer, &target);
            repaint(&mut scene, round);
            renderer.sync(&mut scene, VIEWPORT).expect("buffers");

            let pixels = target.read(&mut renderer).expect("the pixels");
            for (x, what) in [(4, "quad"), (20, "picture"), (36, "glyph")] {
                assert_eq!(at(&pixels, x, 4), color, "the {what} of round {round}");
            }
            color = [BLUE, GREEN, RED][round % 3];
        }
        target.draw(&mut renderer, Rgba::WHITE).expect("a frame");
        let pixels = target.read(&mut renderer).expect("the pixels");
        for x in [4, 20, 36] {
            assert_eq!(at(&pixels, x, 4), color, "the last change, at {x}");
        }
    }

    #[test]
    fn what_is_gone_leaves_its_memory_to_what_comes() {
        let Some((gpu, mut renderer)) = open() else {
            return;
        };
        let target = Offscreen::new(&gpu, 48, 16, Turn::None).expect("a target");
        let mut scene = scene();
        for round in 0..400 {
            let layer = scene.order()[0];
            let rect = Rect::new(0.0, 0.0, 8.0, 8.0);
            let many = 1 + round * 7 % 300;
            let ids: Vec<_> = (0..many)
                .map(|_| scene[layer].quads.insert(rect, QuadStyle::fill(BLUE)))
                .collect();
            renderer.sync(&mut scene, VIEWPORT).expect("buffers");
            target.draw(&mut renderer, Rgba::WHITE).expect("a frame");
            for id in ids {
                scene[layer].quads.remove(id);
            }
        }
        renderer.finish();
        assert_eq!(renderer.columns.blocks(), 1, "one block holds so little");
    }
}
